// @contract PDG-03_LEXICAL_SHADOWING
// @min_lang_version 8
// @constructs block_shadowing, local_var_declaration
// @assert DATA_DEP(inner_def, inner_use, x)
// @assert DATA_DEP(field_def, outer_use, x)
// @assert NO_DATA_DEP(inner_def, outer_use, x)
package cpgspec;

public class Pdg03LexicalShadowing {
    private int x;

    public int run(boolean flag) {
        this.x = 1; // @site field_def
        int inner = 0;
        if (flag) {
            int x = 99; // @site inner_def
            inner = x; // @site inner_use
        }
        return this.x + inner; // @site outer_use
    }
}
