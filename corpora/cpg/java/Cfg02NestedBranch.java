// @contract CFG-02_NESTED_BRANCH
// @min_lang_version 8
// @constructs if_statement, assignment_expression
// @assert CFG_PATH(entry, inner_then)
// @assert CFG_PATH(entry, inner_else)
// @assert CFG_PATH(entry, outer_else)
// @assert CFG_PATH(inner_then, merge)
// @assert CFG_PATH(inner_else, merge)
// @assert CFG_PATH(outer_else, merge)
// @assert NO_CFG_PATH(inner_then, inner_else)
// @assert NO_CFG_PATH(inner_then, outer_else)
// @assert NO_CFG_PATH(outer_else, inner_then)
package cpgspec;

public class Cfg02NestedBranch {
    public static int run(boolean a, boolean b) {
        int out = 0; // @site entry
        if (a) {
            if (b) {
                out = 1; // @site inner_then
            } else {
                out = 2; // @site inner_else
            }
        } else {
            out = 3; // @site outer_else
        }
        return out; // @site merge
    }
}
