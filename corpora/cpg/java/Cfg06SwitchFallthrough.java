// @contract CFG-06_SWITCH_FALLTHROUGH
// @min_lang_version 8
// @constructs switch_statement, switch_fallthrough, break_statement
// @assert CFG_PATH(case_one, case_two)
// @assert CFG_PATH(case_two, merge)
// @assert CFG_PATH(case_three, merge)
// @assert NO_CFG_PATH(case_two, case_three)
// @assert NO_CFG_PATH(case_three, case_one)
package cpgspec;

public class Cfg06SwitchFallthrough {
    public static int run(int code) {
        int out = 0;
        switch (code) {
            case 1:
                out += 1; // @site case_one
            case 2:
                out += 2; // @site case_two
                break;
            case 3:
                out += 3; // @site case_three
                break;
            default:
                out = -1;
                break;
        }
        return out; // @site merge
    }
}
