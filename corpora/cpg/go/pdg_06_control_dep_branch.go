// @contract PDG-06_CONTROL_DEP_BRANCH
// @constructs if_statement, assignment_statement
// @assert CTRL_DEP(branch_pred, then_stmt)
// @assert CTRL_DEP(branch_pred, else_stmt)
// @assert NO_CTRL_DEP(then_stmt, branch_pred)
// @assert NO_CTRL_DEP(then_stmt, else_stmt)
package cpgspec

func Pdg06ControlDepBranch(flag bool) int {
	out := 0
	if flag { // @site branch_pred
		out = 1 // @site then_stmt
	} else {
		out = 2 // @site else_stmt
	}
	return out
}
