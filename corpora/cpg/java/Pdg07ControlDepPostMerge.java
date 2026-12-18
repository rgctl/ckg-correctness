// @contract PDG-07_CONTROL_DEP_POST_MERGE
// @min_lang_version 8
// @constructs if_statement, assignment_expression
// @assert CTRL_DEP(branch_pred, then_stmt)
// @assert NO_CTRL_DEP(branch_pred, post_merge)
package cpgspec;

public class Pdg07ControlDepPostMerge {
    public static int run(boolean flag) {
        int out = 0;
        if (flag) { // @site branch_pred
            out = 1; // @site then_stmt
        }
        int done = out + 10; // @site post_merge
        return done;
    }
}
