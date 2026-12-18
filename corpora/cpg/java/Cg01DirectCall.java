// @contract CG-01_DIRECT_CALL
// @min_lang_version 8
// @constructs static_method_call
// @assert CALL_EDGE(call_site, target_decl)
// @assert NO_CALL_EDGE(call_site, decoy_decl)
package cpgspec;

public class Cg01DirectCall {
    private static int target(int x) { // @site target_decl
        return x + 1;
    }

    private static int decoy(int x) { // @site decoy_decl
        return x + 2;
    }

    public static int run(int x) {
        return target(x); // @site call_site
    }
}
