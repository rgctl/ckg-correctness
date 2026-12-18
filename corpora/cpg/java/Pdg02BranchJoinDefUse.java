// @contract PDG-02_BRANCH_JOIN_DEF_USE
// @min_lang_version 8
// @constructs if_statement, assignment_expression
// @assert DATA_DEP(def_then, use_join, val)
// @assert DATA_DEP(def_else, use_join, val)
// @assert NO_DATA_DEP(def_then, def_else, val)
// @assert NO_DATA_DEP(def_else, def_then, val)
package cpgspec;

public class Pdg02BranchJoinDefUse {
    public static int run(boolean flag) {
        int val;
        if (flag) {
            val = 10; // @site def_then
        } else {
            val = 20; // @site def_else
        }
        return val + 1; // @site use_join
    }
}
