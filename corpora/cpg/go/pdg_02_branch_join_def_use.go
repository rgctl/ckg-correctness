// @contract PDG-02_BRANCH_JOIN_DEF_USE
// @constructs if_statement, assignment_statement
// @assert DATA_DEP(def_then, use_merge, v)
// @assert DATA_DEP(def_else, use_merge, v)
// @assert NO_DATA_DEP(def_then, def_else, v)
// @assert NO_DATA_DEP(def_else, def_then, v)
package cpgspec

func Pdg02BranchJoinDefUse(cond bool) int {
	var v int
	if cond {
		v = 10 // @site def_then
	} else {
		v = 20 // @site def_else
	}
	return v + 1 // @site use_merge
}
