// @contract CFG-07_EARLY_RETURN_DEAD_CODE
// @min_lang_version 8
// @constructs if_statement, return_statement
// @assert CFG_PATH(cond_hdr, early_ret)
// @assert CFG_PATH(cond_hdr, normal_path)
// @assert NO_CFG_PATH(early_ret, normal_path)
// @assert NO_CFG_PATH(normal_path, early_ret)
package cpgspec;

public class Cfg07EarlyReturnDeadCode {
    public static int run(boolean abort) {
        if (abort) { // @site cond_hdr
            return -1; // @site early_ret
        }
        int res = 42; // @site normal_path
        return res;
    }
}
