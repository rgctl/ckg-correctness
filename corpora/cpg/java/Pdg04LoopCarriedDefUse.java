// @contract PDG-04_LOOP_CARRIED_DEF_USE
// @min_lang_version 8
// @constructs for_statement, assignment_expression
// @assert DATA_DEP(init_acc, body_read, acc)
// @assert DATA_DEP(body_write, body_read, acc)
// @assert DATA_DEP(body_write, final_ret, acc)
// @assert NO_DATA_DEP(final_ret, init_acc, acc)
package cpgspec;

public class Pdg04LoopCarriedDefUse {
    public static int run(int n) {
        int acc = 1; // @site init_acc
        for (int i = 0; i < n; i++) {
            int prev = acc; // @site body_read
            acc = prev + i; // @site body_write
        }
        return acc; // @site final_ret
    }
}
