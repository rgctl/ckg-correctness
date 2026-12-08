// @contract PDG-01_STRAIGHT_LINE_DEF_USE
// @constructs short_var_declaration, assignment_statement
// @assert DATA_DEP(def_x, use_x, x)
// @assert NO_DATA_DEP(use_x, def_x, x)
// @assert NO_DATA_DEP(def_y, use_x, y)
package cpgspec

func Pdg01StraightLineDefUse(a int) int {
	x := a + 1 // @site def_x
	y := 10    // @site def_y
	z := x * 2 // @site use_x
	return z + y
}
