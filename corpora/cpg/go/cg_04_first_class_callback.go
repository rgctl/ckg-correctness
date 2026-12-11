// @contract CG-04_FIRST_CLASS_CALLBACK
// @constructs function_value_call
// @assert CALL_EDGE(call_site, target_fn)
// @assert NO_CALL_EDGE(target_fn, call_site)
package cpgspec

func cg04Target() int { // @site target_fn
	return 7
}

func cg04Decoy() int { // @site decoy_fn
	return 9
}

func cg04Run(cb func() int) int {
	return cb() // @site call_site
}

func Cg04FirstClassCallback() int {
	return cg04Run(cg04Target)
}
