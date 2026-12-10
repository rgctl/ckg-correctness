// @contract CFG-03_LOOP_BACKEDGE
// @constructs for_statement, assignment_statement
// @assert CFG_PATH(init_s, body)
// @assert CFG_PATH(body, cond)
// @assert CFG_PATH(cond, exit_s)
// @assert NO_CFG_PATH(exit_s, body)
// @assert NO_CFG_PATH(exit_s, init_s)
package cpgspec

func Cfg03LoopBackedge(n int) int {
	total := 0 // @site init_s
	for i := 0; i < n; i++ { // @site cond
		total += i // @site body
	}
	return total // @site exit_s
}
