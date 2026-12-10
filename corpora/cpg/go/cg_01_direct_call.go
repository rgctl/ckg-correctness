// @contract CG-01_DIRECT_CALL
// @constructs call_expression
// @assert CALL_EDGE(call_site, target_decl)
// @assert NO_CALL_EDGE(call_site, decoy_decl)
package cpgspec

func cg01Target(x int) int { // @site target_decl
	return x + 1
}

func cg01Decoy(x int) int { // @site decoy_decl
	return x - 1
}

func Cg01DirectCall(x int) int {
	return cg01Target(x) // @site call_site
}
