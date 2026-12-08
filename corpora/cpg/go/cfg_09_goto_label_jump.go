// @contract CFG-09_GOTO_LABEL_JUMP
// @constructs goto_statement, if_statement
// @assert CFG_PATH(jump_stmt, target_lbl)
// @assert CFG_PATH(cond, skipped)
// @assert CFG_PATH(skipped, target_lbl)
// @assert NO_CFG_PATH(jump_stmt, skipped)
// @assert NO_CFG_PATH(target_lbl, jump_stmt)
package cpgspec

func Cfg09GotoLabelJump(skip bool) int {
	v := 0
	if skip { // @site cond
		goto done // @site jump_stmt
	}
	v = 42 // @site skipped
done:
	return v // @site target_lbl
}
