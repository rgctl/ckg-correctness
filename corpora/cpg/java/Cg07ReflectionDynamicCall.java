// @contract CG-07_REFLECTION_DYNAMIC_CALL
// @min_lang_version 8
// @constructs reflect_method_invoke
// @assert CALL_EDGE(reflect_call, ping_decl)
// @assert NO_CALL_EDGE(reflect_call, decoy_decl)
package cpgspec;

import java.lang.reflect.Method;

public class Cg07ReflectionDynamicCall {
    public static final class Service {
        public int ping() { // @site ping_decl
            return 1;
        }

        public int decoy() { // @site decoy_decl
            return 2;
        }
    }

    public static int run() throws Exception {
        Service svc = new Service();
        Method m = Service.class.getMethod("ping");
        return (Integer) m.invoke(svc); // @site reflect_call
    }
}
