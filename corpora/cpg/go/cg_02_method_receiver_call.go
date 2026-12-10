// @contract CG-02_METHOD_RECEIVER_CALL
// @constructs method_selector_call
// @assert CALL_EDGE(call_site, alpha_compute)
// @assert NO_CALL_EDGE(call_site, beta_compute)
package cpgspec

type cg02Alpha struct{}
type cg02Beta struct{}

func (cg02Alpha) Compute(n int) int { // @site alpha_compute
	return n + 1
}

func (cg02Beta) Compute(n int) int { // @site beta_compute
	return n + 2
}

func Cg02MethodReceiverCall(a cg02Alpha, n int) int {
	return a.Compute(n) // @site call_site
}
