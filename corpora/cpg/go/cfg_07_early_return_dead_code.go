// @contract CFG-07_EARLY_RETURN_DEAD_CODE
// @constructs if_statement, return_statement
// @assert CFG_PATH(guard, early_ret)
// @assert CFG_PATH(guard, normal_ret)
// @assert NO_CFG_PATH(early_ret, dead_stmt)
// @assert NO_CFG_PATH(early_ret, normal_ret)
package cpgspec

func Cfg07EarlyReturnDeadCode(x int) int {
	if x < 0 { // @site guard
		return -1 // @site early_ret
		x = 99    // @site dead_stmt
	}
	return x // @site normal_ret
}
