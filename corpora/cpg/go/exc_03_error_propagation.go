// @contract EXC-03_ERROR_PROPAGATION
// @constructs error_return_check, if_statement, return_statement
// @assert CFG_PATH(err_check, err_ret)
// @assert CFG_PATH(err_check, ok_path)
// @assert NO_CFG_PATH(err_ret, ok_path)
// @assert NO_CFG_PATH(ok_path, err_ret)
package cpgspec

import "errors"

func exc03Step(ok bool) (int, error) {
	if !ok {
		return 0, errors.New("boom")
	}
	return 7, nil
}

func Exc03ErrorPropagation(ok bool) (int, error) {
	v, err := exc03Step(ok)
	if err != nil { // @site err_check
		return 0, err // @site err_ret
	}
	return v + 1, nil // @site ok_path
}
