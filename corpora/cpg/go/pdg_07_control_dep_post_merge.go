// @contract PDG-07_CONTROL_DEP_POST_MERGE
// @constructs if_statement, assignment_statement
// @assert CTRL_DEP(branch_pred, then_stmt)
// @assert NO_CTRL_DEP(branch_pred, post_merge)
package cpgspec

func Pdg07ControlDepPostMerge(flag bool) int {
	out := 0
	if flag { // @site branch_pred
		out = 1 // @site then_stmt
	}
	out += 10 // @site post_merge
	return out
}
