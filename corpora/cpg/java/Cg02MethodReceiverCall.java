// @contract CG-02_METHOD_RECEIVER_CALL
// @min_lang_version 8
// @constructs instance_method_call
// @assert CALL_EDGE(call_site, alpha_compute)
// @assert NO_CALL_EDGE(call_site, beta_compute)
package cpgspec;

public class Cg02MethodReceiverCall {
    private static final class Alpha {
        int compute(int n) { // @site alpha_compute
            return n + 1;
        }
    }

    private static final class Beta {
        int compute(int n) { // @site beta_compute
            return n + 2;
        }
    }

    public static int run(int n) {
        Alpha a = new Alpha();
        return a.compute(n); // @site call_site
    }
}
