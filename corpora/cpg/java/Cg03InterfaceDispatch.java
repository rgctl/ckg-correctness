// @contract CG-03_INTERFACE_DISPATCH
// @min_lang_version 8
// @constructs interface_dispatch, instance_method_call
// @assert CALL_EDGE(call_site, mem_save)
// @assert CALL_EDGE(call_site, sql_save)
// @assert NO_CALL_EDGE(call_site, wrong_save)
package cpgspec;

public class Cg03InterfaceDispatch {
    public interface Store {
        int save();
    }

    private static final class MemStore implements Store {
        @Override
        public int save() { // @site mem_save
            return 1;
        }
    }

    private static final class SqlStore implements Store {
        @Override
        public int save() { // @site sql_save
            return 2;
        }
    }

    private static final class WrongStore {
        public int save(int extra) { // @site wrong_save
            return extra;
        }
    }

    public static int run(Store s) {
        return s.save(); // @site call_site
    }
}
