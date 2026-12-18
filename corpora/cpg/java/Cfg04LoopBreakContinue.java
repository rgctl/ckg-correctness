// @contract CFG-04_LOOP_BREAK_CONTINUE
// @min_lang_version 8
// @constructs for_statement, break_statement, continue_statement, labeled_jump_statement
// @assert CFG_PATH(loop_hdr, cont_stmt)
// @assert CFG_PATH(cont_stmt, loop_hdr)
// @assert CFG_PATH(loop_hdr, brk_stmt)
// @assert CFG_PATH(brk_stmt, post_loop)
// @assert CFG_PATH(loop_hdr, tail_stmt)
// @assert NO_CFG_PATH(brk_stmt, tail_stmt)
// @assert NO_CFG_PATH(post_loop, loop_hdr)
package cpgspec;

public class Cfg04LoopBreakContinue {
    public static int run(int n) {
        int total = 0;
        outer:
        for (int i = 0; i < n; i++) { // @site loop_hdr
            if (i == 1) {
                continue outer; // @site cont_stmt
            }
            if (i == 5) {
                break outer; // @site brk_stmt
            }
            total += i; // @site tail_stmt
        }
        return total; // @site post_loop
    }
}
