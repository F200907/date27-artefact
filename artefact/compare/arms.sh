# arms.sh -- the arm table. Sourced by run.sh and ic3.sh; not executable.
#
# The one place a configuration is defined. The tag, the header, the reference
# rows an arm is checked against and the flags an IC3 re-query reuses all derive
# from the arm name, so there is no combination of knobs a caller assembles.
#
# $FIDELITY is on in every arm and is not one of the choices: both flags are
# encoder fidelity, not a semantics option.

ARMS='preemptive cooperative loow loow-det'
FIDELITY='--split-xz --relative'

arm_setup() {
	case $1 in
	preemptive)
		SV2VS_FLAGS=''
		VS_BMC_FLAGS="$FIDELITY"
		ARM_DESC='every position is its own transition; <_σ free; always @* is an event control (LRM 9.2.2.2.2)'
		;;
	cooperative)
		SV2VS_FLAGS='--simulator-order'
		VS_BMC_FLAGS="$FIDELITY"
		ARM_DESC='whole process body is one transition (--simulator-order) -- what a simulator does; <_σ free'
		;;
	loow)
		SV2VS_FLAGS='--simulator-order --star-is-comb'
		VS_BMC_FLAGS="--comb-last $FIDELITY"
		ARM_DESC="cooperative + always @* read as always_comb, triggering after every procedure has started -- the baseline's reading, not the standard's"
		;;
	loow-det)
		SV2VS_FLAGS='--simulator-order --star-is-comb'
		VS_BMC_FLAGS="--comb-last --deterministic $FIDELITY"
		ARM_DESC="the baseline's reading + <_σ = source order (--deterministic): a HOLDS is a claim about that one schedule"
		;;
	*) return 1 ;;
	esac
}
