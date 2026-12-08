// @contract CFG-02_NESTED_BRANCH
// @constructs if_statement, assignment_statement
// @assert CFG_PATH(outer_cond, inner_cond)
// @assert CFG_PATH(inner_cond, inner_then)
// @assert CFG_PATH(inner_cond, inner_else)
// @assert CFG_PATH(outer_cond, outer_else)
// @assert CFG_PATH(inner_then, merge)
// @assert CFG_PATH(outer_else, merge)
// @assert NO_CFG_PATH(inner_then, outer_else)
// @assert NO_CFG_PATH(outer_else, inner_cond)
package cpgspec

func Cfg02NestedBranch(a, b bool) int {
	res := 0
	if a { // @site outer_cond
		if b { // @site inner_cond
			res = 1 // @site inner_then
		} else {
			res = 2 // @site inner_else
		}
	} else {
		res = 3 // @site outer_else
	}
	return res // @site merge
}
