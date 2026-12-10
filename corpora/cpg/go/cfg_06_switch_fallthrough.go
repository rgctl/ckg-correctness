// @contract CFG-06_SWITCH_FALLTHROUGH
// @constructs expression_switch_statement, fallthrough_statement
// @assert CFG_PATH(case_one, case_two)
// @assert CFG_PATH(case_two, merge)
// @assert CFG_PATH(case_three, merge)
// @assert NO_CFG_PATH(case_two, case_three)
// @assert NO_CFG_PATH(case_three, case_one)
package cpgspec

func Cfg06SwitchFallthrough(v int) int {
	out := 0
	switch v {
	case 1:
		out += 1 // @site case_one
		fallthrough
	case 2:
		out += 2 // @site case_two
	case 3:
		out += 4 // @site case_three
	}
	return out // @site merge
}
