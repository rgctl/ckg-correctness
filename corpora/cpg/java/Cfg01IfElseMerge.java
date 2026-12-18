// @contract CFG-01_IF_ELSE_MERGE
// @min_lang_version 8
// @constructs if_statement, ternary_expression, assignment_expression
// @exhaustive true
// @assert CFG_PATH(entry, then_arm)
// @assert CFG_PATH(entry, else_arm)
// @assert CFG_PATH(then_arm, merge)
// @assert CFG_PATH(else_arm, merge)
// @assert NO_CFG_PATH(then_arm, else_arm)
// @assert NO_CFG_PATH(else_arm, then_arm)
package cpgspec;

public class Cfg01IfElseMerge {
    public static int run(boolean flag) {
        int out = 0; // @site entry
        if (flag) {
            out = 1; // @site then_arm
        } else {
            out = 2; // @site else_arm
        }
        return out + (flag ? 10 : 20); // @site merge
    }
}
