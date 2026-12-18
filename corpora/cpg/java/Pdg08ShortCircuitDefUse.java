// @contract PDG-08_SHORT_CIRCUIT_DEF_USE
// @min_lang_version 8
// @constructs short_circuit_expression, if_statement, local_var_declaration
// @assert DATA_DEP(guarded_def, guarded_use, v)
// @assert NO_DATA_DEP(guarded_def, outside_use, v)
package cpgspec;

public class Pdg08ShortCircuitDefUse {
    public static int run(boolean ok, int[] arr) {
        int out = 0;
        if (ok && arr != null && arr.length > 0) {
            int v = arr[0]; // @site guarded_def
            out = v + 1; // @site guarded_use
        }
        return out; // @site outside_use
    }
}
