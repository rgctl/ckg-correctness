// @contract PDG-05_DEF_KILL
// @constructs short_var_declaration, assignment_statement
// @assert DATA_DEP(def_second, use_x, x)
// @assert NO_DATA_DEP(def_first, use_x, x)
package cpgspec

func Pdg05DefKill(n int) int {
	x := n     // @site def_first
	x = 42     // @site def_second
	return x   // @site use_x
}
