// @contract EXC-01_TRY_CATCH_DISPATCH
// @min_lang_version 8
// @constructs try_catch_statement, multi_catch_clause, catch_subtype_ordering, throw_statement
// @assert CFG_PATH(throw_site, catch_specific)
// @assert CFG_PATH(risky_call, catch_multi)
// @assert CFG_PATH(catch_specific, merge)
// @assert CFG_PATH(catch_multi, merge)
// @assert NO_CFG_PATH(throw_site, after_throw)
// @assert NO_CFG_PATH(catch_specific, catch_multi)
package cpgspec;

public class Exc01TryCatchDispatch {
    private static int risky(int x) {
        if (x < 0) {
            throw new IllegalArgumentException("neg");
        }
        return x;
    }

    public static int run(boolean failFast, int v) {
        int out = 0;
        try {
            if (failFast) {
                throw new NumberFormatException("bad"); // @site throw_site
            }
            out = risky(v); // @site risky_call
            out += 1; // @site after_throw
        } catch (NumberFormatException e) {
            out = -1; // @site catch_specific
        } catch (IllegalArgumentException | IllegalStateException e) {
            out = -2; // @site catch_multi
        }
        return out; // @site merge
    }
}
