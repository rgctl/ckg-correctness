// @contract CFG-10_SHORT_CIRCUIT_BOOL
// @min_lang_version 8
// @constructs short_circuit_expression, if_statement
// @assert CFG_PATH(lhs_eval, rhs_eval)
// @assert CFG_PATH(lhs_eval, merge)
// @assert CFG_PATH(rhs_eval, then_arm)
// @assert CFG_PATH(then_arm, merge)
// @assert NO_CFG_PATH(merge, rhs_eval)
// @assert NO_CFG_PATH(merge, then_arm)
package cpgspec;

public class Cfg10ShortCircuitBool {
    private static boolean check(int v) {
        return v > 0;
    }

    public static int run(boolean a, int b) {
        int out = 0;
        if (a // @site lhs_eval
                && check(b)) { // @site rhs_eval
            out = 1; // @site then_arm
        }
        return out; // @site merge
    }
}
