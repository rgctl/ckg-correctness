// @contract CFG-05_SWITCH_MULTIWAY
// @constructs expression_switch_statement, assignment_statement
// @assert CFG_PATH(sw_hdr, case_one)
// @assert CFG_PATH(sw_hdr, case_two)
// @assert CFG_PATH(sw_hdr, case_def)
// @assert CFG_PATH(case_one, merge)
// @assert CFG_PATH(case_two, merge)
// @assert NO_CFG_PATH(case_one, case_two)
// @assert NO_CFG_PATH(case_two, case_def)
package cpgspec

func Cfg05SwitchMultiway(v int) int {
	out := 0
	switch v { // @site sw_hdr
	case 1:
		out = 10 // @site case_one
	case 2:
		out = 20 // @site case_two
	default:
		out = 30 // @site case_def
	}
	return out // @site merge
}
