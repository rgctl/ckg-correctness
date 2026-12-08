// @contract CFG-10_SHORT_CIRCUIT_BOOL
// @constructs short_circuit_expression, if_statement
// @assert CFG_PATH(entry, cond_sc)
// @assert CFG_PATH(cond_sc, then_arm)
// @assert CFG_PATH(cond_sc, after_if)
// @assert NO_CFG_PATH(after_if, then_arm)
// @assert NO_CFG_PATH(then_arm, entry)
package cpgspec

func cfg10Check(n int) bool { return n > 0 }

func Cfg10ShortCircuitBool(p *int) int {
	out := 0 // @site entry
	if p != nil && cfg10Check(*p) { // @site cond_sc
		out = *p // @site then_arm
	}
	return out // @site after_if
}
