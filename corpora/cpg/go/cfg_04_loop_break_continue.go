// @contract CFG-04_LOOP_BREAK_CONTINUE
// @constructs for_statement, break_statement, continue_statement
// @assert CFG_PATH(cont_site, header)
// @assert CFG_PATH(brk_site, exit_s)
// @assert CFG_PATH(tail_body, header)
// @assert NO_CFG_PATH(brk_site, tail_body)
// @assert NO_CFG_PATH(exit_s, header)
package cpgspec

func Cfg04LoopBreakContinue(n int) int {
	sum := 0
	for i := 0; i < n; i++ { // @site header
		if i == 2 {
			continue // @site cont_site
		}
		if i == 5 {
			break // @site brk_site
		}
		sum += i // @site tail_body
	}
	return sum // @site exit_s
}
