#pragma once
#include "slang/ast/Compilation.h"
#include "slang/ast/Expression.h"
#include "slang/ast/SemanticFacts.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <optional>
#include <ostream>
#include <set>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace slang::ast {
class PortConnection;
class SubroutineSymbol;
class CallExpression;
class AssignmentExpression;
class BinaryExpression;
class NamedValueExpression;
class HierarchicalValueExpression;
class UnaryExpression;
class ConditionalExpression;
class ElementSelectExpression;
class RangeSelectExpression;
class ConcatenationExpression;
class ReplicationExpression;
class ConversionExpression;
}

using namespace slang::ast;

// The target expression a port connection drives, or nullptr when the port is
// unconnected. The one unwrap point for `connection->getExpression()`.
const Expression *connectionTargetVS(const PortConnection &conn);

// The symbol a `NamedValueExpression` or `HierarchicalValueExpression` names;
// nullptr for anything else.
const Symbol *referencedSymbolVS(const Expression &expr);

// Port resolution, as one step: `conn` was written in
// `inst`'s instantiation scope, which ConnectionScopeVS enters.
struct port_resolution_t {
  const Expression *conn;
  const InstanceSymbol *inst;
};

// The single port resolution both reference paths share; nullopt when `symbol`
// is not a connected port's internal symbol. Invariant 4
// (DisableInstanceCaching) makes an internal symbol identify one instance's
// port, and `VerySmol::handle(InstanceSymbol)` rejects the entries that would
// be ambiguous.
std::optional<port_resolution_t> portResolutionVS(const Symbol &symbol);

// Invariant 3, as RAII: run the visitor in `inst`'s instantiation scope and
// restore the caller's afterward, a throw included. Never emit a connection
// expression without one.
class ConnectionScopeVS {
public:
  ConnectionScopeVS(scope_t &scope, const InstanceSymbol &inst);
  ~ConnectionScopeVS() { std::swap(scope, saved); }
  ConnectionScopeVS(const ConnectionScopeVS &) = delete;
  ConnectionScopeVS &operator=(const ConnectionScopeVS &) = delete;

private:
  scope_t &scope;
  scope_t saved;
};

// Restore an emitter mode on the way out of the subtree it applies to, a throw
// included -- the modes below are dynamically scoped, not properties of a node.
class ModeGuardVS {
public:
  ModeGuardVS(bool &mode, bool value) : mode(mode), saved(mode) {
    mode = value;
  }
  ~ModeGuardVS() { mode = saved; }
  ModeGuardVS(const ModeGuardVS &) = delete;
  ModeGuardVS &operator=(const ModeGuardVS &) = delete;

private:
  bool &mode;
  bool saved;
};

// The dotted flat-name prefix of everything declared in `scope`, rebuilt from
// the scope's own parent chain: one instanceNameVS segment per enclosing
// instance plus one per enclosing subroutine. Any
// change to the prefix scheme must be made here and in scopePrefixVS.
std::string hierarchicalPrefixVS(const Scope *scope);

// A subroutine's frame is `<declaring scope>.<sub>.<var>`,
// named from the subroutine's own parent chain.
std::string subroutineVarNameVS(const SubroutineSymbol &sub,
                                std::string_view var);

// The scope chain enclosing `s`, outermost first: the scope vector the
// traversal holds while inside it, rebuilt from the parent chain instead.
scope_t enclosingScopeVS(const Scope *s);

// The flat name a value symbol was declared under. Not for a connected port's
// internal symbol (resolved through its port) nor a subroutine local: ask
// portResolutionVS and enclosingSubroutine first.
std::string declaredNameVS(const Symbol &symbol);

// The scalarized-memory test: non-null iff `expr`'s type is a fixed-size
// unpacked array, a name the IR only ever mentions element-by-element.
const FixedSizeUnpackedArrayType *unpackedArrayTypeVS(const Expression &expr);

// Every declared range of a (possibly multi-dimensional) unpacked array,
// outermost first, appended to `dims`; returns the element type they bottom out
// at. Row-major, first index outermost: `reg [7:0] mem [0:3][0:1]` gives
// {[0:3], [0:1]} and `reg [7:0]`, and names like `top.mem.3.1`.
const Type *unpackedDimsVS(const Type &type,
                           std::vector<slang::ConstantRange> &dims);

// Every scalarized element name of an unpacked array declared `base` with
// ranges `dims`, appended to `names` in row-major order (last dimension
// fastest). The one odometer.
void unpackedElemNamesVS(std::string_view base,
                         const std::vector<slang::ConstantRange> &dims,
                         std::vector<std::string> &names);

// A chain of element selects into a scalarized unpacked array, decomposed:
// `mem[i][j]` gives the array reference, one selector per selected dimension
// outermost first, every declared range, and the element type. `selectors`
// shorter than `ranges` means the select stops on a whole row, which is not one
// element and so has no IR name; the callers refuse it.
struct unpacked_select_t {
  const Expression *array;
  std::vector<const Expression *> selectors;
  std::vector<slang::ConstantRange> ranges;
  const Type *elementType;
};

// Non-null iff `expr` selects into an unpacked array at all. The one
// decomposition.
std::optional<unpacked_select_t> unpackedSelectVS(const Expression &expr);

// How many bits one index on `expr` names: 1 for a scalar or a plain packed
// vector, the element width for a packed multi-dimensional array.
int32_t packedElementWidthVS(const Expression &expr);

// Whether a select index on `expr` already is the bit position it names, which
// is so exactly when the declared range is `[N-1:0]`.
bool indexIsPositionVS(const Expression &expr);

// The bit positions, high end first, that the declared-range indices `a` and
// `b` name in the storage `( declared v[N] )` counts: `index - lower`
// descending, `upper - index` ascending, scaled by the element width for a
// packed multi-dimensional array. `a` and `b` come in either order and come
// back ordered by position.
//
// nullopt if an index does not fit an int32, or falls outside the declared
// range of a packed multi-dimensional array, where a scaled out-of-range index
// would land on another element's bits instead of reading x.
std::optional<std::pair<int64_t, int64_t>>
selectSpanVS(const Expression &expr, int64_t a, int64_t b);

// The far end of a range select, given its already-folded left() and right():
// right() itself for a simple range, `left +/- (width-1)` for `+:`/`-:`, which
// 11.5.1 makes numeric in both cases.
int64_t selectFarEndVS(RangeSelectionKind kind, int64_t left, int64_t right);

// Constant folding as free functions; the members of the same name below are
// one-line delegates, so the ( init ) trailer and expressions cannot disagree
// on how a constant is spelled.

// Evaluate in the elaboration-time context. A non-constant expression yields a
// bad ConstantValue and never writes to stderr.
slang::ConstantValue evalAtElaborationVS(const Expression &expr,
                                         Compilation &compilation);

// The sole spelling of a folded constant in the IR: a binary literal, or a
// throw if the value has no integer to spell. No trailing separator.
std::string constantLiteralVS(const slang::ConstantValue &value,
                              slang::SourceManager &sm,
                              slang::SourceLocation location);

// The same spelling as an answer rather than a demand: nullopt where the value
// is not an integer or has no form the grammar's `value` production can carry.
std::optional<std::string>
tryConstantLiteralVS(const slang::ConstantValue &value);

class ExpressionVisitor {
protected:
  slang::SourceManager &sm;
  Compilation &compilation;
  std::ostream &out;
  loopvars_t &loopVariables;
  scope_t &scope;

  const FixedSizeUnpackedArrayType *unpackedArrayType(const Expression &expr);
  std::optional<std::string> flatName(const Expression &expr);
  // emit an already-obtained elaboration-time constant as a binary literal
  void emitConstant(const slang::ConstantValue &value,
                    slang::SourceLocation location);
  slang::ConstantValue evalAtElaboration(const Expression &expr);
  std::optional<int64_t> tryEvalConstant(const Expression &expr);
  // evalAtElaboration extended with the loop variables of the iteration being
  // unrolled, for the positions the IR requires to be literal
  slang::ConstantValue evalWithLoopVars(const Expression &expr);
  // evalWithLoopVars narrowed to a bit position
  std::optional<int64_t> foldSelectPosition(const Expression &expr);
  // emit both bounds of a `select` from the declared-range indices its ends
  // name, in either order: the one place an index becomes a position
  void emitSelectSpan(const Expression &value, int64_t a, int64_t b,
                      slang::SourceLocation location);
  // emit both bounds of a `select` whose low position is `(index*sign + offset)
  // * elemWidth`, computed in the IR because the index is only known at run
  // time; `span` is constant even here (11.5.1)
  void emitDynamicSpan(const Expression &value, const Expression &index,
                       bool indexDescends, int64_t offset, uint32_t span,
                       slang::SourceLocation location);
  // emit an already-computed position, at one width rather than at the width
  // of whatever expression produced it
  void emitPosition(int64_t position, slang::SourceLocation location);
  // emit a signed quantity as an unsigned literal of exactly `width` bits
  void emitWordConstant(int64_t value, uint32_t width,
                        slang::SourceLocation location);
  // emit `expr` widened to exactly `want` bits, sign-filling a signed type
  void emitAtWidth(const Expression &expr, uint32_t want,
                   slang::SourceLocation location);
  // the bounds of `x[a:b]`, whose ends are two declared-range indices
  void emitSimpleRangeBounds(const RangeSelectExpression &sel);
  // the bounds of `x[base +: width]` / `x[base -: width]`, whose left()/right()
  // are a base and a width and so become a pair of indices first
  void emitIndexedSelectBounds(const RangeSelectExpression &sel);
  const SubroutineSymbol *enclosingSubroutine(const Symbol &symbol);
  void addDriver(const Expression &lhs, slang::SourceLocation location);
  // one driver of `base`'s storage, whole or over positions [lo,hi]; follows
  // a port's internal net out to the connected signal
  void pushDriver(const Expression &base, bool whole, int32_t lo, int32_t hi,
                  slang::SourceLocation location);
  // a driver's span re-expressed in the coordinates of the connection
  // expression the port maps onto
  void offsetDriver(const Expression &conn, bool whole, int32_t lo, int32_t hi,
                    slang::SourceLocation location);
  // the positions an index/part-select covers within the signal it selects
  // from, `{lo, hi}`; nullopt when a bound will not fold or falls outside
  std::optional<std::pair<int32_t, int32_t>>
  selectPositions(const Expression &sel);
  bool drivesNet(const Expression &target);

  // Set while emitting a subtree whose context-determined width the IR can only
  // reach by materializing the widening conversions inside it; scoped by
  // needsWidening.
  bool materializeWidening = false;

  // Does `visit` materialize this conversion's extension? The single decision
  // point, which emittedWidth below has to agree with.
  bool materializesWidening(const ConversionExpression &conv,
                            bool materializing);
  // Emit the extension the IR would otherwise drop, as a concatenation in
  // front of the operand: zeros, or the operand's own top bit replicated.
  void emitWidening(const ConversionExpression &conv, bool signFill);
  // The extension itself, in front of already-captured operand text.
  void emitFill(const std::string &text, uint32_t have, uint32_t want,
                bool signFill, slang::SourceLocation location);
  // `n` zero bits as one IR literal: the constant half of a zero-extension
  void emitZeroBits(uint32_t n);
  // emit `expr` into a string rather than into `out`, for text written twice
  std::string capture(const Expression &expr);
  // capture, over an arbitrary emission rather than one expression
  std::string captureWith(const std::function<void()> &emit);
  // The width the IR gives this expression: the self-determined width rule
  // recomputed over what `visit` actually emits.
  uint32_t emittedWidth(const Expression &node, bool materializing);
  // Would emitting `node` transparently come out narrower than the context made
  // it? Throws when even materializing cannot reach the width.
  bool needsWidening(const Expression &node);

  // A $signed/$unsigned cast is inert iff its enclosing self-determined subtree
  // (LRM 11.6.4) has no magnitude-sensitive operator and no width extension.
  // Populated by analyzeCastSubtree, consulted by visitCall.
  std::set<const Expression *> inertCasts;
  // Scans one self-determined subtree for a magnitude-sensitive op or a
  // widening conversion; a nested boundary is excluded and gets its own
  // markInertCasts. Casts found are committed to inertCasts only if the subtree
  // came back clean.
  bool analyzeCastSubtree(const Expression &node,
                          std::vector<const CallExpression *> &casts);

public:
  // Entry point, called once at each self-determined boundary before it is
  // emitted; recurses into nested boundaries.
  void markInertCasts(const Expression &boundary);

protected:

  void visitCall(const CallExpression &call);
  void visitAssignment(const AssignmentExpression &assign);
  void visitBinaryOp(const BinaryExpression &binary);
  void visitNamedValue(const NamedValueExpression &named);
  void visitHierarchicalValue(const HierarchicalValueExpression &hier);
  void visitUnaryOp(const UnaryExpression &unary);
  void visitConditional(const ConditionalExpression &cond);
  void visitElementSelect(const ElementSelectExpression &sel);
  // Read/write one element of a scalarized unpacked array, one dimension per
  // level: an index that folds becomes a name segment, one that does not
  // becomes a select (read) or a chain (write) over that dimension's elements.
  void emitUnpackedRead(const unpacked_select_t &chain, const std::string &base,
                        size_t dim, slang::SourceLocation location);
  // One dimension of a read whose index is only known at run time: a range
  // guard over a mux tree on the bits of `index - lower`
  void emitUnpackedDynamicRead(const unpacked_select_t &chain,
                               const std::string &base, size_t dim,
                               slang::SourceLocation location);
  // one level of that tree: the elements at offsets `[lo, hi]`, chosen by bit
  // `level` of the already-emitted `offset` and the bits below it
  void emitUnpackedTree(const unpacked_select_t &chain, const std::string &base,
                        size_t dim, const std::string &offset, int64_t lo,
                        int64_t hi, int32_t level,
                        slang::SourceLocation location);
  void emitUnpackedWrite(const unpacked_select_t &chain,
                         const std::string &base, size_t dim, const char *op,
                         const Expression &rhs, slang::SourceLocation location);
  // the chain's base name, or a throw naming why this select has none
  std::string unpackedBaseName(const unpacked_select_t &chain, const char *verb,
                               slang::SourceLocation location);
  void visitRangeSelect(const RangeSelectExpression &sel);
  void visitConcatenation(const ConcatenationExpression &concat);
  void visitReplication(const ReplicationExpression &repl);

public:
  ExpressionVisitor(slang::SourceManager &sm, Compilation &compilation,
                    std::ostream &out, scope_t &scope,
                    loopvars_t &loopVariables);

  // set while emitting inlined function bodies: their writes target the
  // function's own module-level state, not drivers of the enclosing block
  bool suppressAssignFlags = false;

  // Set while emitting an assignment target: a conversion on an lvalue extends
  // nothing to materialize. Dynamically scoped, so a port connection resolved
  // into an lvalue position is covered too.
  bool lvalueContext = false;

  // every name (partly) written while visiting; VerySmol merges these per
  // block to reject multiply-driven names (see driver_t in types.hpp)
  std::vector<driver_t> drivers;
  // Count of flattened statement positions emitted so far, matching bmc_nuxmv's
  // Flattener::place one-for-one. Both visitors bump it: ExpressionVisitor
  // itself emits statement forms too.
  size_t positions = 0;
  // record a write to a net: a statement, a continuous assign, or an
  // output/inout port connection
  void recordDriver(const Expression &lhs);

  void visit(const Expression &expr);
  void emitUnknownValue(const Type &type);
  bool isDynamicUnpackedWrite(const Expression &lhs);
};
