// @contract PDG-08_SHORT_CIRCUIT_DEF_USE
// @constructs short_circuit_expression, short_var_declaration
// @assert DATA_DEP(init_ok, pred_sc, ok)
// @assert DATA_DEP(init_val, guarded_use, val)
// @assert NO_DATA_DEP(guarded_use, init_val, val)
package cpgspec

func Pdg08ShortCircuitDefUse(n int) int {
	ok := n > 0 // @site init_ok
	val := n    // @site init_val
	out := 0
	if ok && val > 5 { // @site pred_sc
		out = val * 2 // @site guarded_use
	}
	return out
}
