// @contract CFG-12_RANGE_LOOP_ITERATION
// @constructs range_clause, for_statement
// @assert CFG_PATH(range_hdr, range_body)
// @assert CFG_PATH(range_body, range_hdr)
// @assert CFG_PATH(range_hdr, after_loop)
// @assert NO_CFG_PATH(after_loop, range_body)
package cpgspec

func Cfg12RangeLoopIteration(items []int) int {
	sum := 0
	for _, v := range items { // @site range_hdr
		sum += v // @site range_body
	}
	return sum // @site after_loop
}
