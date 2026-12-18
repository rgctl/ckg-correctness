// @contract CFG-12_RANGE_LOOP_ITERATION
// @min_lang_version 8
// @constructs enhanced_for_statement, compound_assignment_expression
// @assert CFG_PATH(range_hdr, range_body)
// @assert CFG_PATH(range_body, range_hdr)
// @assert CFG_PATH(range_hdr, post_loop)
// @assert NO_CFG_PATH(post_loop, range_body)
package cpgspec;

public class Cfg12RangeLoopIteration {
    public static int run(int[] nums) {
        int sum = 0;
        for (int v : nums) { // @site range_hdr
            sum += v; // @site range_body
        }
        return sum; // @site post_loop
    }
}
