// @contract PDG-09_POINTER_ALIAS_WRITE
// @constructs pointer_dereference_write, assignment_statement
// @assert DATA_DEP(alias_write, read_val, val)
// @assert NO_DATA_DEP(unrelated_write, read_val, other)
package cpgspec

func Pdg09PointerAliasWrite() int {
	val := 1
	other := 2
	ptr := &val
	*ptr = 99   // @site alias_write
	other = 100 // @site unrelated_write
	_ = other
	return val // @site read_val
}
