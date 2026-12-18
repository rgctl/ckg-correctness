// @contract CG-04_FIRST_CLASS_CALLBACK
// @min_lang_version 8
// @constructs functional_callback, static_method_call
// @assert CALL_EDGE(call_site, target_fn)
// @assert NO_CALL_EDGE(call_site, decoy_fn)
package cpgspec;

import java.util.function.IntSupplier;

public class Cg04FirstClassCallback {
    private static int target() { // @site target_fn
        return 7;
    }

    private static int decoy() { // @site decoy_fn
        return 9;
    }

    private static int invoke(IntSupplier cb) {
        return cb.getAsInt(); // @site call_site
    }

    public static int run() {
        return invoke(Cg04FirstClassCallback::target);
    }
}
