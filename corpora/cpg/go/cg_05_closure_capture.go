// @contract CG-05_CLOSURE_CAPTURE
// @constructs func_literal_closure, function_value_call
// @assert CALL_EDGE(call_site, closure_decl)
// @assert DATA_DEP(def_base, closure_use, base)
// @assert NO_CALL_EDGE(call_site, decoy_decl)
// @assert NO_DATA_DEP(def_unused, closure_use, unused)
package cpgspec

func cg05Decoy() int { // @site decoy_decl
	return 0
}

func Cg05ClosureCapture(n int) int {
	base := n + 10 // @site def_base
	unused := 99   // @site def_unused
	_ = unused
	fn := func() int { // @site closure_decl
		return base + 1 // @site closure_use
	}
	return fn() // @site call_site
}
