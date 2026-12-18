// @contract CFG-05_SWITCH_MULTIWAY
// @min_lang_version 14
// @constructs switch_expression_arrow, switch_yield_statement
// @assert CFG_PATH(sw_hdr, case_one)
// @assert CFG_PATH(sw_hdr, case_two)
// @assert CFG_PATH(sw_hdr, case_def)
// @assert CFG_PATH(case_one, merge)
// @assert CFG_PATH(case_two, merge)
// @assert CFG_PATH(case_def, merge)
// @assert NO_CFG_PATH(case_one, case_two)
// @assert NO_CFG_PATH(case_two, case_def)
package cpgspec;

public class Cfg05SwitchMultiway {
    public static int run(int code) {
        int out = switch (code) { // @site sw_hdr
            case 1 -> 10; // @site case_one
            case 2 -> {
                int tmp = 20; // @site case_two
                yield tmp;
            }
            default -> 30; // @site case_def
        };
        return out; // @site merge
    }
}
