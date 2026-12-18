// @contract PDG-05_DEF_KILL
// @min_lang_version 8
// @constructs local_var_declaration, assignment_expression
// @assert DATA_DEP(def_second, use_x, x)
// @assert NO_DATA_DEP(def_first, use_x, x)
package cpgspec;

public class Pdg05DefKill {
    public static int run(int n) {
        int x = n; // @site def_first
        x = 42; // @site def_second
        return x; // @site use_x
    }
}
