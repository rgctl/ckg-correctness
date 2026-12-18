// @contract EXC-02_FINALLY_ON_THROW
// @min_lang_version 8
// @constructs try_catch_statement, finally_block, throw_statement, synchronized_statement
// @assert CFG_PATH(normal_body, finally_arm)
// @assert CFG_PATH(throw_site, finally_arm)
// @assert NO_CFG_PATH(throw_site, normal_body)
// @assert NO_CFG_PATH(finally_arm, throw_site)
package cpgspec;

public class Exc02FinallyOnThrow {
    private static final Object LOCK = new Object();

    public static int run(boolean fail) {
        int out = 0;
        synchronized (LOCK) {
            try {
                if (fail) {
                    throw new IllegalStateException("boom"); // @site throw_site
                }
                out = 1; // @site normal_body
            } finally {
                out += 10; // @site finally_arm
            }
        }
        return out;
    }
}
