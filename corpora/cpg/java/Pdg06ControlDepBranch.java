// @contract PDG-06_CONTROL_DEP_BRANCH
// @min_lang_version 8
// @constructs if_statement, assignment_expression
// @assert CTRL_DEP(branch_pred, then_stmt)
// @assert CTRL_DEP(branch_pred, else_stmt)
// @assert NO_CTRL_DEP(then_stmt, branch_pred)
// @assert NO_CTRL_DEP(else_stmt, then_stmt)
package cpgspec;

public class Pdg06ControlDepBranch {
    public static int run(boolean flag) {
        int out = 0;
        if (flag) { // @site branch_pred
            out = 1; // @site then_stmt
        } else {
            out = 2; // @site else_stmt
        }
        return out;
    }
}
