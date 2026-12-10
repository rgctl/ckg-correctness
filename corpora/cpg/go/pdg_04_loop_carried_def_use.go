// @contract PDG-04_LOOP_CARRIED_DEF_USE
// @constructs for_statement, assignment_statement
// @assert DATA_DEP(init_acc, body_read, acc)
// @assert DATA_DEP(body_write, body_read, acc)
// @assert DATA_DEP(body_write, final_ret, acc)
// @assert NO_DATA_DEP(final_ret, init_acc, acc)
package cpgspec

func Pdg04LoopCarriedDefUse(n int) int {
	acc := 1 // @site init_acc
	for i := 0; i < n; i++ {
		prev := acc      // @site body_read
		acc = prev + i   // @site body_write
	}
	return acc // @site final_ret
}
