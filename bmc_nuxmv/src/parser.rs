use std::num::ParseIntError;

use pest::Parser;
use pest::iterators::{Pair, Pairs};
use pest_derive::Parser;

use crate::ast::{
    AtomicSet, BinaryOp, Bit, Block, BundledSet, Design, Edge, EventItem, Expression, Init, Label,
    NetKind, ProceduralKind, Statement, UnaryOp, Value, Variable,
};

#[derive(Debug, Eq, PartialEq)]
pub enum ParseError {
    IntError(ParseIntError),
    BitError(String),
    PestError(pest::error::Error<Rule>),
    Unimplemented,
    UnexpectedNone,
    UnexpectedRule(Rule, &'static str),
}

pub type ParseResult<S> = std::result::Result<S, ParseError>;

#[derive(Debug, Parser)]
#[grammar = "grammar.pest"]
pub struct VSParser;

pub fn check(input: &str) -> ParseResult<crate::ast::Design> {
    let pairs = VSParser::parse(Rule::top, input).map_err(ParseError::PestError)?;
    parse(pairs)
}

fn parse_number(pair: Pair<'_, Rule>) -> ParseResult<usize> {
    debug_assert_eq!(pair.as_rule(), Rule::number);
    match pair.as_rule() {
        Rule::number => match pair.as_str().parse() {
            Ok(n) => Ok(n),
            Err(e) => Err(ParseError::IntError(e)),
        },
        r => Err(ParseError::UnexpectedRule(r, "number")),
    }
}

fn parse_bit(pair: Pair<'_, Rule>) -> ParseResult<Bit> {
    debug_assert_eq!(pair.as_rule(), Rule::bit);
    match pair.as_str() {
        "0" => Ok(Bit::Zero),
        "1" => Ok(Bit::One),
        "x" | "X" => Ok(Bit::X),
        "z" | "Z" => Ok(Bit::Z),
        s => Err(ParseError::BitError(s.to_string())),
    }
}

/// `<number>` -> [`Value::Number`]; `<width>'[s]b<bits>` -> [`Value::BV`].
/// The declared width and `s` marker are kept even when narrower than the
/// body (`2'b1`): a word-level SMV constant needs both.
fn parse_value(pair: Pair<'_, Rule>) -> ParseResult<Value> {
    debug_assert_eq!(pair.as_rule(), Rule::value);
    let mut inner = pair.into_inner();
    let number = parse_number(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let mut signed = false;
    let mut bits = Vec::new();
    for p in inner {
        match p.as_rule() {
            Rule::signed => signed = true,
            Rule::bit => bits.push(parse_bit(p)?),
            r => return Err(ParseError::UnexpectedRule(r, "signed | bit")),
        }
    }
    if bits.is_empty() {
        Ok(Value::Number(number))
    } else {
        Ok(Value::BV {
            width: number,
            signed,
            bits,
        })
    }
}

fn parse_label(pair: Pair<'_, Rule>) -> ParseResult<Label> {
    debug_assert_eq!(pair.as_rule(), Rule::label);
    pair.into_inner().map(parse_number).collect()
}

fn parse_binary_op(pair: Pair<'_, Rule>) -> ParseResult<BinaryOp> {
    match pair.as_rule() {
        Rule::add => Ok(BinaryOp::Add),
        Rule::sub => Ok(BinaryOp::Sub),
        Rule::mul => Ok(BinaryOp::Times),
        Rule::pow => Ok(BinaryOp::Power),
        Rule::div => Ok(BinaryOp::Div),
        Rule::modulo => Ok(BinaryOp::Mod),
        Rule::xor => Ok(BinaryOp::Xor),
        Rule::bit_and => Ok(BinaryOp::BitAnd),
        Rule::bit_or => Ok(BinaryOp::BitOr),
        Rule::logic_and => Ok(BinaryOp::LogicAnd),
        Rule::logic_or => Ok(BinaryOp::LogicOr),
        Rule::rshift => Ok(BinaryOp::RightShift),
        Rule::lshift => Ok(BinaryOp::LeftShift),
        Rule::eq => Ok(BinaryOp::Equal),
        Rule::ceq => Ok(BinaryOp::CaseEqual),
        Rule::neq => Ok(BinaryOp::NotEqual),
        Rule::cneq => Ok(BinaryOp::CaseNotEqual),
        Rule::lte => Ok(BinaryOp::LessThan),
        Rule::leq => Ok(BinaryOp::LessThanEqual),
        Rule::gte => Ok(BinaryOp::GreaterThan),
        Rule::geq => Ok(BinaryOp::GreaterThanEqual),
        Rule::div_s => Ok(BinaryOp::DivSigned),
        Rule::mod_s => Ok(BinaryOp::ModSigned),
        Rule::rshift_s => Ok(BinaryOp::RightShiftSigned),
        Rule::lte_s => Ok(BinaryOp::LessThanSigned),
        Rule::leq_s => Ok(BinaryOp::LessThanEqualSigned),
        Rule::gte_s => Ok(BinaryOp::GreaterThanSigned),
        Rule::geq_s => Ok(BinaryOp::GreaterThanEqualSigned),
        r => Err(ParseError::UnexpectedRule(r, "binary operator")),
    }
}

fn parse_unary_op(pair: Pair<'_, Rule>) -> ParseResult<UnaryOp> {
    match pair.as_rule() {
        Rule::bit_not => Ok(UnaryOp::BitNot),
        Rule::logic_not => Ok(UnaryOp::LogicNot),
        Rule::negate => Ok(UnaryOp::Negate),
        Rule::reduce_and => Ok(UnaryOp::ReduceAnd),
        Rule::reduce_or => Ok(UnaryOp::ReduceOr),
        Rule::reduce_xor => Ok(UnaryOp::ReduceXor),
        r => Err(ParseError::UnexpectedRule(r, "unary operator")),
    }
}

fn parse_expr(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::expr);
    let inner = pair.into_inner().next().ok_or(ParseError::UnexpectedNone)?;
    match inner.as_rule() {
        Rule::id => Ok(Expression::Var(inner.as_str().to_string())),
        Rule::value => Ok(Expression::Value(parse_value(inner)?)),
        Rule::binary => parse_binary(inner),
        Rule::unary => parse_unary(inner),
        Rule::select => parse_select(inner),
        Rule::conditional => parse_conditional(inner),
        Rule::concat => parse_concat(inner),
        Rule::resolve => parse_resolve(inner),
        Rule::mintypmax => parse_mintypmax(inner),
        Rule::call => parse_call_expr(inner),
        r => Err(ParseError::UnexpectedRule(
            r,
            "id | value | binary | unary | select | conditional | concat | resolve | mintypmax \
             | call",
        )),
    }
}

fn parse_binary(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::binary);
    let mut inner = pair.into_inner();
    let op = parse_binary_op(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let left = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let right = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Expression::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn parse_unary(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::unary);
    let mut inner = pair.into_inner();
    let op = parse_unary_op(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let expr = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Expression::Unary {
        op,
        expr: Box::new(expr),
    })
}

fn parse_select(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::select);
    let mut inner = pair.into_inner();
    let min = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let max = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let value = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Expression::Select {
        min: Box::new(min),
        max: Box::new(max),
        value: Box::new(value),
    })
}

fn parse_conditional(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::conditional);
    let mut inner = pair.into_inner();
    let cond = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let left = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let right = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Expression::Conditional {
        cond: Box::new(cond),
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn parse_concat(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::concat);
    let exprs = pair
        .into_inner()
        .map(parse_expr)
        .collect::<ParseResult<Vec<_>>>()?;
    Ok(Expression::Concat(exprs))
}

fn parse_resolve(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::resolve);
    let mut inner = pair.into_inner();
    let head = inner.next().ok_or(ParseError::UnexpectedNone)?;
    let kind = match head.as_rule() {
        Rule::net_wire => NetKind::Wire,
        Rule::net_wand => NetKind::WAnd,
        Rule::net_wor => NetKind::WOr,
        r => return Err(ParseError::UnexpectedRule(r, "wire | wand | wor")),
    };
    let drivers = inner.map(parse_expr).collect::<ParseResult<Vec<_>>>()?;
    Ok(Expression::Resolve { kind, drivers })
}

fn parse_mintypmax(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    debug_assert_eq!(pair.as_rule(), Rule::mintypmax);
    let mut inner = pair.into_inner();
    let min = parse_value(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let typ = parse_value(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let max = parse_value(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Expression::MinTypMax { min, typ, max })
}

fn parse_stmt(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::stmt);
    let inner = pair.into_inner().next().ok_or(ParseError::UnexpectedNone)?;
    match inner.as_rule() {
        Rule::ls => parse_ls(inner),
        Rule::if_then_else => parse_if_then_else(inner),
        Rule::if_then => parse_if_then(inner),
        Rule::while_loop => parse_while(inner),
        Rule::dowhile_loop => parse_dowhile(inner),
        Rule::forever_loop => parse_forever(inner),
        Rule::blocking_assign => parse_blocking_assign(inner),
        Rule::non_blocking_assign => parse_non_blocking_assign(inner),
        Rule::skip => Ok(Statement::Skip),
        Rule::delay => parse_delay(inner),
        Rule::event => parse_event(inner),
        Rule::finish => Ok(Statement::Finish),
        Rule::call => parse_call(inner),
        Rule::assert => parse_assert(inner),
        r => Err(ParseError::UnexpectedRule(
            r,
            "ls | if_then_else | if_then | while | dowhile | forever | blocking_assign | non_blocking_assign | skip | delay | event | finish | call | assert",
        )),
    }
}

fn parse_while(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::while_loop);
    let mut inner = pair.into_inner();
    let cond = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let body = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::While {
        cond,
        body: Box::new(body),
    })
}

fn parse_dowhile(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::dowhile_loop);
    let mut inner = pair.into_inner();
    let cond = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let body = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::DoWhile {
        cond,
        body: Box::new(body),
    })
}

fn parse_forever(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::forever_loop);
    let mut inner = pair.into_inner();
    let body = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::Forever {
        body: Box::new(body),
    })
}

fn parse_ls(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::ls);
    let stmts = pair
        .into_inner()
        .map(parse_stmt)
        .collect::<ParseResult<Vec<_>>>()?;
    Ok(Statement::List(stmts))
}

fn parse_if_then(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::if_then);
    let mut inner = pair.into_inner();
    let cond = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let then_branch = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::IfThenElse {
        cond,
        then_branch: Box::new(then_branch),
        else_branch: Box::new(Statement::Skip),
    })
}

fn parse_if_then_else(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::if_then_else);
    let mut inner = pair.into_inner();
    let cond = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let then_branch = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let else_branch = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::IfThenElse {
        cond,
        then_branch: Box::new(then_branch),
        else_branch: Box::new(else_branch),
    })
}

fn parse_blocking_assign(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::blocking_assign);
    let mut inner = pair.into_inner();
    let left = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let right = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::BlockingAssign { left, right })
}

// Only reachable by parsing `Rule::non_blocking_assign` directly: within
// `stmt`, ordered choice never falls through to it from a full statement.
fn parse_non_blocking_assign(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::non_blocking_assign);
    let mut inner = pair.into_inner();
    let left = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let right = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::NonBlockingAssign { left, right })
}

fn parse_delay(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::delay);
    let mut inner = pair.into_inner();
    let time = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let stmt = parse_stmt(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::Delay {
        time,
        stmt: Box::new(stmt),
    })
}

fn parse_event_item(pair: Pair<'_, Rule>) -> ParseResult<EventItem> {
    debug_assert_eq!(pair.as_rule(), Rule::event_item);
    let mut inner = pair.into_inner();
    let first = inner.next().ok_or(ParseError::UnexpectedNone)?;
    match first.as_rule() {
        Rule::posedge => {
            let expr = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
            Ok(EventItem {
                edge: Edge::Pos,
                expr,
            })
        }
        Rule::negedge => {
            let expr = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
            Ok(EventItem {
                edge: Edge::Neg,
                expr,
            })
        }
        Rule::bothedge => {
            let expr = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
            Ok(EventItem {
                edge: Edge::Both,
                expr,
            })
        }
        Rule::expr => {
            let expr = parse_expr(first)?;
            Ok(EventItem {
                edge: Edge::Level,
                expr,
            })
        }
        r => Err(ParseError::UnexpectedRule(
            r,
            "posedge | negedge | bothedge | expr",
        )),
    }
}

fn parse_event(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::event);
    let mut items = Vec::new();
    let mut stmt = None;
    for p in pair.into_inner() {
        match p.as_rule() {
            Rule::event_item => items.push(parse_event_item(p)?),
            Rule::stmt => stmt = Some(parse_stmt(p)?),
            r => return Err(ParseError::UnexpectedRule(r, "event_item | stmt")),
        }
    }
    let stmt = stmt.ok_or(ParseError::UnexpectedNone)?;
    Ok(Statement::Event {
        items,
        stmt: Box::new(stmt),
    })
}

/// Split a `call` pair into its callee name and argument expressions.
fn parse_call_parts(pair: Pair<'_, Rule>) -> ParseResult<(String, Vec<Expression>)> {
    debug_assert_eq!(pair.as_rule(), Rule::call);
    let mut inner = pair.into_inner();
    let name = inner
        .next()
        .ok_or(ParseError::UnexpectedNone)?
        .as_str()
        .to_string();
    let args = inner.map(parse_expr).collect::<ParseResult<Vec<_>>>()?;
    Ok((name, args))
}

/// Statement-position call: `$finish`, `$display`. No site: invoked for
/// effect, so two occurrences need not be told apart.
fn parse_call(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    let (name, args) = parse_call_parts(pair)?;
    Ok(Statement::Call { name, args })
}

/// Expression-position call: `$random`, `$signed`, `$unsigned`. The
/// [`crate::ast::SiteId`] is the pair's byte offset in the IR text.
fn parse_call_expr(pair: Pair<'_, Rule>) -> ParseResult<Expression> {
    let site = pair.as_span().start();
    let (name, args) = parse_call_parts(pair)?;
    Ok(Expression::Call { name, args, site })
}

fn parse_assert(pair: Pair<'_, Rule>) -> ParseResult<Statement> {
    debug_assert_eq!(pair.as_rule(), Rule::assert);
    let mut inner = pair.into_inner();
    let expr = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Statement::Assertion(expr))
}

/// `( bundled <label>+ )` is `Bundled`: `assign` blocks that fire
/// together. A one-label bundle is legal and means exactly one block.
fn parse_bundled(pair: Pair<'_, Rule>) -> ParseResult<BundledSet> {
    debug_assert_eq!(pair.as_rule(), Rule::bundled);
    pair.into_inner().map(parse_label).collect()
}

/// `( atomic <label> <pos>+ )` is `Atomic_l`: statement positions
/// inside one process that may not be preempted.
fn parse_atomic(pair: Pair<'_, Rule>) -> ParseResult<AtomicSet> {
    debug_assert_eq!(pair.as_rule(), Rule::atomic);
    let mut inner = pair.into_inner();
    let label = parse_label(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let positions = inner.map(parse_number).collect::<ParseResult<Vec<_>>>()?;
    if positions.is_empty() {
        return Err(ParseError::UnexpectedNone);
    }
    Ok(AtomicSet { label, positions })
}

fn parse_variable(pair: Pair<'_, Rule>) -> ParseResult<Variable> {
    debug_assert_eq!(pair.as_rule(), Rule::variable);
    let inner = pair.into_inner().next().ok_or(ParseError::UnexpectedNone)?;
    match inner.as_rule() {
        Rule::scalar => {
            let id = inner
                .into_inner()
                .next()
                .ok_or(ParseError::UnexpectedNone)?;
            Ok(Variable::Scalar(id.as_str().to_string()))
        }
        // `array` is an atomic (`@`) rule, so it yields no inner pairs for its
        // `id`/`number` sub-rules; parse its text directly instead.
        Rule::array => {
            let text = inner.as_str();
            let bracket = text.find('[').ok_or(ParseError::UnexpectedNone)?;
            let name = text[..bracket].to_string();
            let size = text[bracket + 1..text.len() - 1]
                .parse()
                .map_err(ParseError::IntError)?;
            Ok(Variable::Sized { name, size })
        }
        r => Err(ParseError::UnexpectedRule(r, "scalar | array")),
    }
}

fn parse_variable_list(pair: Pair<'_, Rule>) -> ParseResult<Vec<Variable>> {
    pair.into_inner().map(parse_variable).collect()
}

/// `( init <variable> <value> )`: a declaration initialiser.
fn parse_init(pair: Pair<'_, Rule>) -> ParseResult<Init> {
    debug_assert_eq!(pair.as_rule(), Rule::init);
    let mut inner = pair.into_inner();
    let variable = parse_variable(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    let value = parse_value(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
    Ok(Init { variable, value })
}

fn parse_block(pair: Pair<'_, Rule>) -> ParseResult<Block> {
    debug_assert_eq!(pair.as_rule(), Rule::block);
    let mut pairs = pair.into_inner();
    let label_pair = pairs.next().ok_or(ParseError::UnexpectedNone)?;
    let label = parse_label(label_pair)?;
    let body = pairs.next().ok_or(ParseError::UnexpectedNone)?;
    match body.as_rule() {
        Rule::initial => {
            let stmt_pair = body.into_inner().next().ok_or(ParseError::UnexpectedNone)?;
            let stmt = parse_stmt(stmt_pair)?;
            Ok(Block::Initial { label, stmt })
        }
        Rule::always_comb | Rule::always_ff | Rule::always => {
            let kind = match body.as_rule() {
                Rule::always_comb => ProceduralKind::AlwaysComb,
                Rule::always_ff => ProceduralKind::AlwaysFf,
                Rule::always => ProceduralKind::Always,
                _ => unreachable!(),
            };
            let stmt_pair = body.into_inner().next().ok_or(ParseError::UnexpectedNone)?;
            let stmt = parse_stmt(stmt_pair)?;
            Ok(Block::Procedural { label, kind, stmt })
        }
        Rule::cont_assign => {
            let mut inner = body.into_inner();
            let left = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
            let right = parse_expr(inner.next().ok_or(ParseError::UnexpectedNone)?)?;
            Ok(Block::ContAssign { label, left, right })
        }
        r => Err(ParseError::UnexpectedRule(
            r,
            "initial | always_comb | always_ff | always | cont_assign",
        )),
    }
}

pub(crate) fn parse(mut pairs: Pairs<Rule>) -> ParseResult<Design> {
    let top = match pairs.next() {
        Some(pair) if pair.as_rule() == Rule::top => Ok(pair),
        Some(pair) => Err(ParseError::UnexpectedRule(pair.as_rule(), "top")),
        None => Err(ParseError::UnexpectedNone),
    }?;
    let mut design = Design::new();
    let mut inners = top.into_inner();
    while let Some(pair) = inners.next() {
        match pair.as_rule() {
            Rule::block => {
                let block = parse_block(pair)?;
                design.blocks.push(block);
            }
            Rule::declared => {
                design.declared.extend(parse_variable_list(pair)?);
            }
            Rule::inputs => {
                design.inputs.extend(parse_variable_list(pair)?);
            }
            Rule::init => {
                design.inits.push(parse_init(pair)?);
            }
            Rule::bundled => {
                let bundled = parse_bundled(pair)?;
                design.bundled.push(bundled);
            }
            Rule::atomic => {
                let atomic = parse_atomic(pair)?;
                design.atomics.push(atomic);
            }
            r => {
                return Err(ParseError::UnexpectedRule(
                    r,
                    "block | declared | inputs | init | bundled | atomic",
                ));
            }
        }
    }
    Ok(design)
}

#[cfg(test)]
mod tests {
    use miette::GraphicalReportHandler;
    use pest::Parser;

    use super::*;

    /// Parses `input` as the given grammar rule, for exercising individual
    /// `parse_*` functions in isolation.
    fn parse_rule(rule: Rule, input: &str) -> Pair<'_, Rule> {
        VSParser::parse(rule, input)
            .unwrap_or_else(|e| panic!("failed to parse {input:?} as {rule:?}: {e}"))
            .next()
            .unwrap()
    }

    /// An unsigned literal whose declared width equals its bit count (the
    /// common `4'b1010` shape). Spell out `Value::BV` when they differ.
    fn ubv(bits: Vec<Bit>) -> Value {
        Value::BV {
            width: bits.len(),
            signed: false,
            bits,
        }
    }

    #[test]
    fn test_value_plain_number() {
        let pair = parse_rule(Rule::value, "0");
        assert_eq!(parse_value(pair).unwrap(), Value::Number(0));
    }

    #[test]
    fn test_value_bitvector() {
        let pair = parse_rule(Rule::value, "4'b1010");
        assert_eq!(
            parse_value(pair).unwrap(),
            ubv(vec![Bit::One, Bit::Zero, Bit::One, Bit::Zero])
        );
    }

    #[test]
    fn test_value_bitvector_unknown() {
        let pair = parse_rule(Rule::value, "4'bxxxx");
        assert_eq!(
            parse_value(pair).unwrap(),
            ubv(vec![Bit::X, Bit::X, Bit::X, Bit::X])
        );
    }

    #[test]
    fn test_value_signed_bitvector() {
        let pair = parse_rule(Rule::value, "3'sb101");
        assert_eq!(
            parse_value(pair).unwrap(),
            Value::BV {
                width: 3,
                signed: true,
                bits: vec![Bit::One, Bit::Zero, Bit::One],
            }
        );
    }

    // sv2vs really does emit narrow bodies for wide literals
    // (`( assign ( select 32'sb1 32'sb0 top.x ) 2'b1 )`).
    #[test]
    fn test_value_keeps_declared_width_wider_than_body() {
        let pair = parse_rule(Rule::value, "2'b1");
        assert_eq!(
            parse_value(pair).unwrap(),
            Value::BV {
                width: 2,
                signed: false,
                bits: vec![Bit::One],
            }
        );
    }

    #[test]
    fn test_value_keeps_width_and_sign_of_wide_signed_literal() {
        let pair = parse_rule(Rule::value, "32'sb0");
        assert_eq!(
            parse_value(pair).unwrap(),
            Value::BV {
                width: 32,
                signed: true,
                bits: vec![Bit::Zero],
            }
        );
    }

    #[test]
    fn test_value_extends_body_to_declared_width() {
        // Zero-extended, never x-filled: see Value::BV.
        let pair = parse_rule(Rule::value, "4'b1");
        let bits = parse_value(pair).unwrap().extended_bits().unwrap();
        assert_eq!(bits, vec![Bit::Zero, Bit::Zero, Bit::Zero, Bit::One]);
    }

    #[test]
    fn test_value_number_has_no_extended_bits() {
        let pair = parse_rule(Rule::value, "15");
        assert_eq!(parse_value(pair).unwrap().extended_bits(), None);
    }

    #[test]
    fn test_expr_var() {
        let pair = parse_rule(Rule::expr, "main.value1");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Var("main.value1".to_string())
        );
    }

    #[test]
    fn test_expr_binary() {
        let pair = parse_rule(Rule::expr, "( + 1 2 )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Binary {
                op: BinaryOp::Add,
                left: Box::new(Expression::Value(Value::Number(1))),
                right: Box::new(Expression::Value(Value::Number(2))),
            }
        );
    }

    #[test]
    fn test_expr_binary_adjacent_bitvector_literals() {
        // `value` is compound-atomic (see grammar.pest); two adjacent sized
        // literals with no operand between them must still round-trip.
        let pair = parse_rule(Rule::expr, "( + 1'b1 1'b1 )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Binary {
                op: BinaryOp::Add,
                left: Box::new(Expression::Value(ubv(vec![Bit::One]))),
                right: Box::new(Expression::Value(ubv(vec![Bit::One]))),
            }
        );
    }

    // Each of these shares a prefix with a shorter operator (`==`, `>`, `&`,
    // `|`); ordering in the grammar's `binary` alternation matters.
    #[test]
    fn test_expr_binary_prefixed_operators() {
        for (src, op) in [
            ("( === main.a main.b )", BinaryOp::CaseEqual),
            ("( >= main.a main.b )", BinaryOp::GreaterThanEqual),
            ("( && main.a main.b )", BinaryOp::LogicAnd),
            ("( || main.a main.b )", BinaryOp::LogicOr),
        ] {
            let pair = parse_rule(Rule::expr, src);
            assert_eq!(
                parse_expr(pair).unwrap(),
                Expression::Binary {
                    op,
                    left: Box::new(Expression::Var("main.a".to_string())),
                    right: Box::new(Expression::Var("main.b".to_string())),
                },
                "failed on {src:?}"
            );
        }
    }

    #[test]
    fn test_expr_case_inequality() {
        let pair = parse_rule(Rule::expr, "( !== main.value1 4'bxxxx )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Binary {
                op: BinaryOp::CaseNotEqual,
                left: Box::new(Expression::Var("main.value1".to_string())),
                right: Box::new(Expression::Value(ubv(vec![Bit::X, Bit::X, Bit::X, Bit::X]))),
            }
        );
    }

    #[test]
    fn test_expr_unary() {
        let pair = parse_rule(Rule::expr, "( ! main.flag )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Unary {
                op: UnaryOp::LogicNot,
                expr: Box::new(Expression::Var("main.flag".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_reduce_and() {
        let pair = parse_rule(Rule::expr, "( u& top.x )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Unary {
                op: UnaryOp::ReduceAnd,
                expr: Box::new(Expression::Var("top.x".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_reduce_or() {
        let pair = parse_rule(Rule::expr, "( u| top.x )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Unary {
                op: UnaryOp::ReduceOr,
                expr: Box::new(Expression::Var("top.x".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_reduce_xor() {
        let pair = parse_rule(Rule::expr, "( u^ top.x )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Unary {
                op: UnaryOp::ReduceXor,
                expr: Box::new(Expression::Var("top.x".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_conditional() {
        let pair = parse_rule(Rule::expr, "( ? main.sel 1 0 )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Conditional {
                cond: Box::new(Expression::Var("main.sel".to_string())),
                left: Box::new(Expression::Value(Value::Number(1))),
                right: Box::new(Expression::Value(Value::Number(0))),
            }
        );
    }

    #[test]
    fn test_expr_resolve() {
        for (src, kind) in [
            ("( resolve wire top.w._d0 top.w._d1 )", NetKind::Wire),
            ("( resolve wand top.w._d0 top.w._d1 )", NetKind::WAnd),
            ("( resolve wor top.w._d0 top.w._d1 )", NetKind::WOr),
        ] {
            let pair = parse_rule(Rule::expr, src);
            assert_eq!(
                parse_expr(pair).unwrap(),
                Expression::Resolve {
                    kind,
                    drivers: vec![
                        Expression::Var("top.w._d0".to_string()),
                        Expression::Var("top.w._d1".to_string()),
                    ],
                }
            );
        }
    }

    /// Variadic: a net with four drivers is one head, not a nest of pairs.
    #[test]
    fn test_expr_resolve_is_n_ary() {
        let pair = parse_rule(
            Rule::expr,
            "( resolve wire ( select 1 0 top.w._d0 ) 2'bzz 2'b01 )",
        );
        let Expression::Resolve { kind, drivers } = parse_expr(pair).unwrap() else {
            panic!("not a resolution");
        };
        assert_eq!(kind, NetKind::Wire);
        assert_eq!(drivers.len(), 3);
    }

    #[test]
    fn test_expr_select() {
        let pair = parse_rule(Rule::expr, "( select 3 0 main.bus )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Select {
                min: Box::new(Expression::Value(Value::Number(3))),
                max: Box::new(Expression::Value(Value::Number(0))),
                value: Box::new(Expression::Var("main.bus".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_select_dynamic() {
        let pair = parse_rule(Rule::expr, "( select top.i top.i top.x )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Select {
                min: Box::new(Expression::Var("top.i".to_string())),
                max: Box::new(Expression::Var("top.i".to_string())),
                value: Box::new(Expression::Var("top.x".to_string())),
            }
        );
    }

    #[test]
    fn test_expr_concat() {
        let pair = parse_rule(Rule::expr, "( concat main.a main.b )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::Concat(vec![
                Expression::Var("main.a".to_string()),
                Expression::Var("main.b".to_string()),
            ])
        );
    }

    #[test]
    fn test_expr_mintypmax() {
        let pair = parse_rule(Rule::expr, "( mintypmax 1 2 3 )");
        assert_eq!(
            parse_expr(pair).unwrap(),
            Expression::MinTypMax {
                min: Value::Number(1),
                typ: Value::Number(2),
                max: Value::Number(3),
            }
        );
    }

    #[test]
    fn test_stmt_assert() {
        let pair = parse_rule(Rule::stmt, "( assert 0 )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Assertion(Expression::Value(Value::Number(0)))
        );
    }

    #[test]
    fn test_stmt_blocking_assign() {
        let pair = parse_rule(Rule::stmt, "( := main.value1 4'b101 )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::BlockingAssign {
                left: Expression::Var("main.value1".to_string()),
                right: Expression::Value(Value::BV {
                    width: 4,
                    signed: false,
                    bits: vec![Bit::One, Bit::Zero, Bit::One]
                }),
            }
        );
    }

    #[test]
    fn test_stmt_non_blocking_assign_direct() {
        let pair = parse_rule(Rule::non_blocking_assign, "<= main.a main.b");
        assert_eq!(
            parse_non_blocking_assign(pair).unwrap(),
            Statement::NonBlockingAssign {
                left: Expression::Var("main.a".to_string()),
                right: Expression::Var("main.b".to_string()),
            }
        );
    }

    #[test]
    fn test_stmt_if_then() {
        let pair = parse_rule(Rule::stmt, "( if main.cond ( assert 1 ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::IfThenElse {
                cond: Expression::Var("main.cond".to_string()),
                then_branch: Box::new(Statement::Assertion(Expression::Value(Value::Number(1)))),
                else_branch: Box::new(Statement::Skip),
            }
        );
    }

    #[test]
    fn test_stmt_if_then_else() {
        let pair = parse_rule(Rule::stmt, "( if main.cond ( assert 1 ) ( assert 0 ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::IfThenElse {
                cond: Expression::Var("main.cond".to_string()),
                then_branch: Box::new(Statement::Assertion(Expression::Value(Value::Number(1)))),
                else_branch: Box::new(Statement::Assertion(Expression::Value(Value::Number(0)))),
            }
        );
    }

    #[test]
    fn test_stmt_delay() {
        let pair = parse_rule(Rule::stmt, "( delay 15 ( noop ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Delay {
                time: Expression::Value(Value::Number(15)),
                stmt: Box::new(Statement::Skip),
            }
        );
    }

    #[test]
    fn test_stmt_call() {
        let pair = parse_rule(Rule::stmt, "( call finish )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Call {
                name: "finish".to_string(),
                args: vec![],
            }
        );
    }

    #[test]
    fn test_stmt_call_with_args() {
        let pair = parse_rule(Rule::stmt, "( call display main.a main.b )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Call {
                name: "display".to_string(),
                args: vec![
                    Expression::Var("main.a".to_string()),
                    Expression::Var("main.b".to_string()),
                ],
            }
        );
    }

    #[test]
    fn test_stmt_finish() {
        let pair = parse_rule(Rule::stmt, "( finish )");
        assert_eq!(parse_stmt(pair).unwrap(), Statement::Finish);
    }

    #[test]
    fn test_stmt_ls() {
        let pair = parse_rule(Rule::stmt, "( ls ( assert 1 ) ( call finish ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::List(vec![
                Statement::Assertion(Expression::Value(Value::Number(1))),
                Statement::Call {
                    name: "finish".to_string(),
                    args: vec![],
                },
            ])
        );
    }

    #[test]
    fn test_stmt_while() {
        let pair = parse_rule(Rule::stmt, "( while main.cond ( := main.i main.j ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::While {
                cond: Expression::Var("main.cond".to_string()),
                body: Box::new(Statement::BlockingAssign {
                    left: Expression::Var("main.i".to_string()),
                    right: Expression::Var("main.j".to_string()),
                }),
            }
        );
    }

    #[test]
    fn test_stmt_dowhile() {
        let pair = parse_rule(Rule::stmt, "( dowhile main.cond ( noop ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::DoWhile {
                cond: Expression::Var("main.cond".to_string()),
                body: Box::new(Statement::Skip),
            }
        );
    }

    #[test]
    fn test_stmt_forever() {
        let pair = parse_rule(Rule::stmt, "( forever ( delay 10 ( noop ) ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Forever {
                body: Box::new(Statement::Delay {
                    time: Expression::Value(Value::Number(10)),
                    stmt: Box::new(Statement::Skip),
                }),
            }
        );
    }

    // `forever` and `finish` share a first letter, and `dowhile` and `delay`
    // share three: the ordered choice in `stmt` must not commit to the wrong
    // head. Both spellings still parse to what they always were.
    #[test]
    fn loop_heads_do_not_shadow_finish_or_delay() {
        let pair = parse_rule(Rule::stmt, "( finish )");
        assert_eq!(parse_stmt(pair).unwrap(), Statement::Finish);
        let pair = parse_rule(Rule::stmt, "( delay 1 ( noop ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Delay {
                time: Expression::Value(Value::Number(1)),
                stmt: Box::new(Statement::Skip),
            }
        );
    }

    #[test]
    fn implicit_is_no_longer_an_ir_form() {
        // `@(*)` is made explicit by sv2vs; `( implicit S )` is a hard error.
        assert!(super::check("( block 0 ( always ( implicit ( noop ) ) ) )").is_err());
    }

    #[test]
    fn test_stmt_event_edge() {
        let pair = parse_rule(
            Rule::stmt,
            "( event ( ( posedge top.clk ) ( negedge top.a ) ) ( <= top.q top.a ) )",
        );
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Event {
                items: vec![
                    EventItem {
                        edge: Edge::Pos,
                        expr: Expression::Var("top.clk".to_string()),
                    },
                    EventItem {
                        edge: Edge::Neg,
                        expr: Expression::Var("top.a".to_string()),
                    },
                ],
                stmt: Box::new(Statement::NonBlockingAssign {
                    left: Expression::Var("top.q".to_string()),
                    right: Expression::Var("top.a".to_string()),
                }),
            }
        );
    }

    #[test]
    fn test_stmt_event_level() {
        let pair = parse_rule(Rule::stmt, "( event ( top.clk ) ( noop ) )");
        assert_eq!(
            parse_stmt(pair).unwrap(),
            Statement::Event {
                items: vec![EventItem {
                    edge: Edge::Level,
                    expr: Expression::Var("top.clk".to_string()),
                }],
                stmt: Box::new(Statement::Skip),
            }
        );
    }

    #[test]
    fn test_block_initial() {
        let pair = parse_rule(Rule::block, "block 0 ( initial ( assert 1 ) )");
        assert_eq!(
            parse_block(pair).unwrap(),
            Block::Initial {
                label: vec![0],
                stmt: Statement::Assertion(Expression::Value(Value::Number(1))),
            }
        );
    }

    #[test]
    fn test_block_always_comb() {
        let pair = parse_rule(
            Rule::block,
            "block 1 ( always_comb ( := main.value1 4'b101 ) )",
        );
        assert_eq!(
            parse_block(pair).unwrap(),
            Block::Procedural {
                label: vec![1],
                kind: ProceduralKind::AlwaysComb,
                stmt: Statement::BlockingAssign {
                    left: Expression::Var("main.value1".to_string()),
                    right: Expression::Value(Value::BV {
                        width: 4,
                        signed: false,
                        bits: vec![Bit::One, Bit::Zero, Bit::One]
                    }),
                },
            }
        );
    }

    #[test]
    fn test_block_cont_assign() {
        let pair = parse_rule(Rule::block, "block 2 ( assign main.out main.in )");
        assert_eq!(
            parse_block(pair).unwrap(),
            Block::ContAssign {
                label: vec![2],
                left: Expression::Var("main.out".to_string()),
                right: Expression::Var("main.in".to_string()),
            }
        );
    }

    #[test]
    fn test_block_dotted_label() {
        let pair = parse_rule(Rule::block, "block 0.1.2 ( initial ( noop ) )");
        assert_eq!(
            parse_block(pair).unwrap(),
            Block::Initial {
                label: vec![0, 1, 2],
                stmt: Statement::Skip,
            }
        );
    }

    #[test]
    fn test_bundled_single_label() {
        // A bundle of one is legal: it just means one block fires alone.
        let pair = parse_rule(Rule::bundled, "bundled 0.1");
        let expected: BundledSet = vec![vec![0, 1]];
        assert_eq!(parse_bundled(pair).unwrap(), expected);
    }

    #[test]
    fn test_variable_scalar() {
        let pair = parse_rule(Rule::variable, "main.value1");
        assert_eq!(
            parse_variable(pair).unwrap(),
            Variable::Scalar("main.value1".to_string())
        );
    }

    #[test]
    fn test_variable_array() {
        let pair = parse_rule(Rule::variable, "main.value2[4]");
        assert_eq!(
            parse_variable(pair).unwrap(),
            Variable::Sized {
                name: "main.value2".to_string(),
                size: 4,
            }
        );
    }

    #[test]
    fn test_parse_full_design() -> ParseResult<()> {
        let input = "( block 0 ( initial  ( ls ( if ( !== main.value1 4'bxxxx )  ( assert 0 ) ) ( delay 15 ( noop ) ) ( if ( !== main.value1 4'b101 )  ( assert 0 ) ( ls ( assert 1 ) ( call finish ) ) ) ) ) )
( block 1 ( always_comb ( := main.value1 4'b101 ) ) )
( inputs )
( declared main.value2[4] )";
        let p = VSParser::parse(Rule::top, input).map_err(|e| e.with_path("<input>"));
        let p = match p {
            Ok(p) => p,
            Err(err) => {
                let mut output = String::new();
                GraphicalReportHandler::new()
                    .render_report(&mut output, &err.into_miette())
                    .unwrap();
                panic!("{output}");
            }
        };
        let design = parse(p)?;

        assert_eq!(design.blocks.len(), 2);
        assert_eq!(design.atomics, Vec::<AtomicSet>::new());
        assert_eq!(design.inputs, vec![]);
        assert_eq!(
            design.declared,
            vec![Variable::Sized {
                name: "main.value2".to_string(),
                size: 4,
            }]
        );

        match &design.blocks[0] {
            Block::Initial { label, stmt } => {
                assert_eq!(label, &vec![0]);
                match stmt {
                    Statement::List(stmts) => assert_eq!(stmts.len(), 3),
                    s => panic!("expected a List statement, got {s:?}"),
                }
            }
            b => panic!("expected an Initial block, got {b:?}"),
        }
        match &design.blocks[1] {
            Block::Procedural { label, kind, stmt } => {
                assert_eq!(label, &vec![1]);
                assert_eq!(kind, &ProceduralKind::AlwaysComb);
                assert_eq!(
                    stmt,
                    &Statement::BlockingAssign {
                        left: Expression::Var("main.value1".to_string()),
                        right: Expression::Value(Value::BV {
                            width: 4,
                            signed: false,
                            bits: vec![Bit::One, Bit::Zero, Bit::One]
                        }),
                    }
                );
            }
            b => panic!("expected a Procedural block, got {b:?}"),
        }

        Ok(())
    }

    // Forms the grammar + parser learned for the paper-alignment deltas.

    // General `always` block, mixing blocking and non-blocking assignments:
    // under the relaxed subset a block need be neither _comb nor _ff.

    #[test]
    fn test_block_always_mixed_assignments() {
        let pair = parse_rule(
            Rule::block,
            "block 5 ( always ( ls ( := top.a top.b ) ( <= top.q top.a ) ) )",
        );
        assert_eq!(
            parse_block(pair).unwrap(),
            Block::Procedural {
                label: vec![5],
                kind: ProceduralKind::Always,
                stmt: Statement::List(vec![
                    Statement::BlockingAssign {
                        left: Expression::Var("top.a".to_string()),
                        right: Expression::Var("top.b".to_string()),
                    },
                    Statement::NonBlockingAssign {
                        left: Expression::Var("top.q".to_string()),
                        right: Expression::Var("top.a".to_string()),
                    },
                ]),
            }
        );
    }

    #[test]
    fn test_block_always_with_event_control() {
        // The general block commonly wraps an event control alongside edge
        // polarity and a mixed body.
        let pair = parse_rule(
            Rule::block,
            "block 6 ( always ( event ( ( posedge top.clk ) ) ( ls ( := top.n ( + top.n 1'b1 ) ) ( <= top.q top.n ) ) ) )",
        );
        match parse_block(pair).unwrap() {
            Block::Procedural {
                label,
                kind: ProceduralKind::Always,
                ..
            } => assert_eq!(label, vec![6]),
            b => panic!("expected an `always` Procedural block, got {b:?}"),
        }
    }

    #[test]
    fn test_always_comb_precedes_always_in_ordered_choice() {
        // `always_comb` must precede `always` in the block alternation (see
        // grammar.pest) or pest's ordered choice leaves `_comb` unconsumed.
        assert!(check("( block 0 ( always_comb ( noop ) ) )").is_ok());
        assert!(check("( block 1 ( always ( noop ) ) )").is_ok());
    }

    // `bundled` (a label set) and `atomic` (a position set) are separate
    // trailers.

    #[test]
    fn test_bundled_label_list() {
        let pair = parse_rule(Rule::bundled, "bundled 1.2 1.3 1.4");
        let expected: BundledSet = vec![vec![1, 2], vec![1, 3], vec![1, 4]];
        assert_eq!(parse_bundled(pair).unwrap(), expected);
    }

    #[test]
    fn test_bundled_labels_are_not_flattened() {
        // `label` must match exactly one dotted number, not a flattened sequence.
        let design = check("( bundled 1.2 1.3 )").unwrap();
        assert_eq!(design.bundled, vec![vec![vec![1, 2], vec![1, 3]]]);
    }

    #[test]
    fn test_atomic_positions() {
        let pair = parse_rule(Rule::atomic, "atomic 1.2 3 4 5");
        assert_eq!(
            parse_atomic(pair).unwrap(),
            AtomicSet {
                label: vec![1, 2],
                positions: vec![3, 4, 5],
            }
        );
    }

    #[test]
    fn test_atomic_and_bundled_are_separate_trailers() {
        let design = check("( bundled 0 1 )\n( atomic 2 1 2 )").unwrap();
        assert_eq!(design.bundled, vec![vec![vec![0], vec![1]]]);
        assert_eq!(
            design.atomics,
            vec![AtomicSet {
                label: vec![2],
                positions: vec![1, 2],
            }]
        );
    }

    // `ee` includes the both-edge `@(edge e)` form.

    #[test]
    fn test_event_item_both_edge() {
        let pair = parse_rule(Rule::event_item, "( edge top.clk )");
        assert_eq!(
            parse_event_item(pair).unwrap(),
            EventItem {
                edge: Edge::Both,
                expr: Expression::Var("top.clk".to_string()),
            }
        );
    }

    #[test]
    fn test_event_all_three_polarities_in_one_list() {
        let pair = parse_rule(
            Rule::stmt,
            "( event ( ( posedge top.a ) ( negedge top.b ) ( edge top.c ) top.d ) ( noop ) )",
        );
        let Statement::Event { items, .. } = parse_stmt(pair).unwrap() else {
            panic!("expected an Event statement");
        };
        let edges: Vec<_> = items.iter().map(|i| &i.edge).collect();
        assert_eq!(
            edges,
            vec![&Edge::Pos, &Edge::Neg, &Edge::Both, &Edge::Level]
        );
    }

    // `( init <var> <value> )` is `logic a = 1'b1`, i.e. `σ₀(v) = e`;
    // without it the encoder cannot reach the initial state.

    #[test]
    fn test_init_trailer() {
        let design = check("( init top.a 1'b1 )\n( declared top.a[0] )").unwrap();
        assert_eq!(
            design.inits,
            vec![Init {
                variable: Variable::Scalar("top.a".to_string()),
                value: Value::BV {
                    width: 1,
                    signed: false,
                    bits: vec![Bit::One],
                },
            }]
        );
    }

    #[test]
    fn test_init_trailer_sized_variable() {
        let design = check("( init top.x[4] 4'b1010 )").unwrap();
        assert_eq!(
            design.inits[0].variable,
            Variable::Sized {
                name: "top.x".to_string(),
                size: 4,
            }
        );
    }

    // `call` in expression position (`$random`, `$signed`, `$unsigned`):
    // see SiteId for why the site is load-bearing.

    #[test]
    fn test_call_in_expr_position_parses() {
        assert!(
            check(
                "( block 0 ( initial ( ls ( := top.r ( + ( call random ) ( call random ) ) ) ( call finish ) ) ) )"
            )
            .is_ok()
        );
    }

    #[test]
    fn test_expr_call_signed_operands() {
        // `q = $signed(n) / $signed(d)` -> a Div whose operands are call exprs.
        let pair = parse_rule(
            Rule::expr,
            "( / ( call signed top.n ) ( call signed top.d ) )",
        );
        match parse_expr(pair).unwrap() {
            Expression::Binary {
                op: BinaryOp::Div,
                left,
                right,
            } => {
                assert!(
                    matches!(*left, Expression::Call { .. }),
                    "left operand should be a call expression, got {left:?}"
                );
                assert!(
                    matches!(*right, Expression::Call { .. }),
                    "right operand should be a call expression, got {right:?}"
                );
            }
            e => panic!("expected a Div binary expression, got {e:?}"),
        }
    }

    #[test]
    fn test_signed_operator_heads_parse() {
        // Seven heads, each the signed reading of an existing one. The
        // ordered-choice hazard is the point of the table: every signed head
        // has its unsigned twin as a proper prefix, so a misordered `binary`
        // rule commits to the twin and leaves the `s` for `expr` to choke on.
        for (text, want) in [
            ("( /s top.a top.b )", BinaryOp::DivSigned),
            ("( %s top.a top.b )", BinaryOp::ModSigned),
            ("( >>s top.a top.b )", BinaryOp::RightShiftSigned),
            ("( <s top.a top.b )", BinaryOp::LessThanSigned),
            ("( <=s top.a top.b )", BinaryOp::LessThanEqualSigned),
            ("( >s top.a top.b )", BinaryOp::GreaterThanSigned),
            ("( >=s top.a top.b )", BinaryOp::GreaterThanEqualSigned),
        ] {
            let pair = parse_rule(Rule::expr, text);
            match parse_expr(pair).unwrap() {
                Expression::Binary { op, .. } => assert_eq!(op, want, "for {text}"),
                e => panic!("expected a binary expression for {text}, got {e:?}"),
            }
        }
    }

    #[test]
    fn test_unsigned_heads_still_parse_beside_their_signed_twins() {
        for (text, want) in [
            ("( / top.a top.b )", BinaryOp::Div),
            ("( % top.a top.b )", BinaryOp::Mod),
            ("( >> top.a top.b )", BinaryOp::RightShift),
            ("( < top.a top.b )", BinaryOp::LessThan),
            ("( <= top.a top.b )", BinaryOp::LessThanEqual),
            ("( > top.a top.b )", BinaryOp::GreaterThan),
            ("( >= top.a top.b )", BinaryOp::GreaterThanEqual),
        ] {
            let pair = parse_rule(Rule::expr, text);
            match parse_expr(pair).unwrap() {
                Expression::Binary { op, .. } => assert_eq!(op, want, "for {text}"),
                e => panic!("expected a binary expression for {text}, got {e:?}"),
            }
        }
    }

    #[test]
    fn test_power_head_parses_and_does_not_shadow_multiply() {
        // `**` has `*` as a proper prefix, the same ordered-choice hazard the
        // signed heads have: a misordered `binary` rule commits to `*` and
        // leaves the second `*` for `expr` to choke on.
        for (text, want) in [
            ("( ** top.a top.b )", BinaryOp::Power),
            ("( * top.a top.b )", BinaryOp::Times),
        ] {
            let pair = parse_rule(Rule::expr, text);
            match parse_expr(pair).unwrap() {
                Expression::Binary { op, .. } => assert_eq!(op, want, "for {text}"),
                e => panic!("expected a binary expression for {text}, got {e:?}"),
            }
        }
    }

    #[test]
    fn test_signed_negative_literal_parses_with_its_marker() {
        // sv2vs spells a negative constant as two's-complement bits at its own
        // width, keeping `s`: the marker is what makes widening sign-extend.
        let pair = parse_rule(Rule::expr, "6'sb111001");
        match parse_expr(pair).unwrap() {
            Expression::Value(Value::BV {
                width,
                signed,
                bits,
            }) => {
                assert_eq!(width, 6);
                assert!(signed, "the `s` marker must survive parsing");
                assert_eq!(bits.len(), 6);
            }
            e => panic!("expected a signed BV literal, got {e:?}"),
        }
    }

    #[test]
    fn test_expr_call_distinct_sites() {
        // Driven through `check()` rather than a bare `parse_expr` so the test
        // only pins the observable invariant (distinct sites), not where they
        // get assigned.
        let design =
            check("( block 0 ( initial ( := top.r ( + ( call random ) ( call random ) ) ) ) )")
                .unwrap();
        let block = design.blocks.into_iter().next().expect("one block");
        let Block::Initial { stmt, .. } = block else {
            panic!("expected an initial block");
        };
        let Statement::BlockingAssign { right, .. } = stmt else {
            panic!("expected a blocking assign");
        };
        let Expression::Binary { left, right, .. } = right else {
            panic!("expected a binary expression");
        };
        match (*left, *right) {
            (Expression::Call { site: s0, .. }, Expression::Call { site: s1, .. }) => {
                assert_ne!(s0, s1, "two $random call sites must be distinct")
            }
            (l, r) => panic!("expected two Call operands, got {l:?} and {r:?}"),
        }
    }
}
