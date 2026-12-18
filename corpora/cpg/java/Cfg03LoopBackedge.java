// @contract CFG-03_LOOP_BACKEDGE
// @min_lang_version 8
// @constructs for_statement, while_statement, do_while_statement, compound_assignment_expression
// @assert CFG_PATH(for_hdr, for_body)
// @assert CFG_PATH(for_body, for_hdr)
// @assert CFG_PATH(for_hdr, while_hdr)
// @assert CFG_PATH(while_hdr, while_body)
// @assert CFG_PATH(while_body, while_hdr)
// @assert CFG_PATH(do_body, do_cond)
// @assert CFG_PATH(do_cond, do_body)
// @assert CFG_PATH(do_cond, post_loop)
// @assert NO_CFG_PATH(post_loop, for_body)
// @assert NO_CFG_PATH(post_loop, do_body)
package cpgspec;

public class Cfg03LoopBackedge {
    public static int run(int n) {
        int sum = 0;
        for (int i = 0; i < n; i++) { // @site for_hdr
            sum += i; // @site for_body
        }
        int k = n;
        while (k > 0) { // @site while_hdr
            sum += k; // @site while_body
            k--;
        }
        int m = 0;
        do {
            m += 1; // @site do_body
        } while (m < n); // @site do_cond
        return sum + m; // @site post_loop
    }
}
