// @contract EXC-04_PANIC_RECOVER_DEFER
// @constructs panic_recover, defer_statement
// @assert CFG_PATH(panic_site, recover_body)
// @assert NO_CFG_PATH(panic_site, after_panic)
// @assert NO_CFG_PATH(recover_body, panic_site)
package cpgspec

func Exc04PanicRecoverDefer(trigger bool) (recovered bool) {
	defer func() {
		if recover() != nil {
			recovered = true // @site recover_body
		}
	}()
	if trigger {
		panic("halt") // @site panic_site
	}
	return false // @site after_panic
}
