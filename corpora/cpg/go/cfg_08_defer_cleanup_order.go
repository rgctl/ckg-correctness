// @contract CFG-08_DEFER_CLEANUP_ORDER
// @constructs defer_statement, return_statement
// @assert CFG_PATH(reg_first, reg_second)
// @assert CFG_PATH(reg_second, body_ret)
// @assert CFG_PATH(body_ret, defer_second_body)
// @assert CFG_PATH(defer_second_body, defer_first_body)
// @assert NO_CFG_PATH(defer_first_body, defer_second_body)
// @assert NO_CFG_PATH(defer_first_body, reg_first)
package cpgspec

func Cfg08DeferCleanupOrder(log *[]int) int {
	defer func() { // @site reg_first
		*log = append(*log, 1) // @site defer_first_body
	}()
	defer func() { // @site reg_second
		*log = append(*log, 2) // @site defer_second_body
	}()
	return len(*log) // @site body_ret
}
