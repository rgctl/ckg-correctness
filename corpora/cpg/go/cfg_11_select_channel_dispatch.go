// @contract CFG-11_SELECT_CHANNEL_DISPATCH
// @constructs select_statement, assignment_statement
// @assert CFG_PATH(sel_hdr, recv_a)
// @assert CFG_PATH(sel_hdr, recv_b)
// @assert CFG_PATH(recv_a, merge)
// @assert CFG_PATH(recv_b, merge)
// @assert NO_CFG_PATH(recv_a, recv_b)
// @assert NO_CFG_PATH(recv_b, recv_a)
package cpgspec

func Cfg11SelectChannelDispatch(a, b <-chan int) int {
	out := 0
	select { // @site sel_hdr
	case v := <-a:
		out = v // @site recv_a
	case v := <-b:
		out = v + 1 // @site recv_b
	}
	return out // @site merge
}
