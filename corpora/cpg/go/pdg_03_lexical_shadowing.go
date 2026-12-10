// @contract PDG-03_LEXICAL_SHADOWING
// @constructs lexical_block_shadowing, short_var_declaration
// @assert DATA_DEP(outer_def, outer_use, x)
// @assert DATA_DEP(inner_def, inner_use, x)
// @assert NO_DATA_DEP(inner_def, outer_use, x)
// @assert NO_DATA_DEP(outer_def, inner_use, x)
package cpgspec

func Pdg03LexicalShadowing(flag bool) int {
	x := 1 // @site outer_def
	acc := 0
	if flag {
		x := 2  // @site inner_def
		acc = x // @site inner_use
	}
	return x + acc // @site outer_use
}
