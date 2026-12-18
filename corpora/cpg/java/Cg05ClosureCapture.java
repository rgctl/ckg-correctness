// @contract CG-05_CLOSURE_CAPTURE
// @min_lang_version 8
// @constructs lambda_capture, functional_callback
// @assert CALL_EDGE(call_site, closure_decl)
// @assert DATA_DEP(def_base, closure_use, base)
// @assert NO_CALL_EDGE(call_site, decoy_decl)
package cpgspec;

import java.util.function.IntSupplier;

public class Cg05ClosureCapture {
    private static int decoy() { // @site decoy_decl
        return 0;
    }

    public static int run(int seed) {
        int base = seed + 5; // @site def_base
        IntSupplier fn = () -> { // @site closure_decl
            return base * 2; // @site closure_use
        };
        return fn.getAsInt(); // @site call_site
    }
}
