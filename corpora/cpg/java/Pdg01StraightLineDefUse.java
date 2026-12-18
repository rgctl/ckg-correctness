// @contract PDG-01_STRAIGHT_LINE_DEF_USE
// @min_lang_version 8
// @constructs local_var_declaration, assignment_expression, compound_assignment_expression
// @assert DATA_DEP(def_x, use_x, x)
// @assert NO_DATA_DEP(use_x, def_x, x)
// @assert NO_DATA_DEP(def_y, use_x, y)
package cpgspec;

public class Pdg01StraightLineDefUse {
    public static int run(int a) {
        int x = a + 1; // @site def_x
        int y = 10; // @site def_y
        int z = x * 2; // @site use_x
        z += y;
        return z;
    }
}
