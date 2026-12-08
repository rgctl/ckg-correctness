// @contract CG-03_INTERFACE_DISPATCH
// @constructs interface_dispatch, method_selector_call
// @assert CALL_EDGE(call_site, mem_save)
// @assert CALL_EDGE(call_site, sql_save)
// @assert NO_CALL_EDGE(call_site, wrong_save)
package cpgspec

type cg03Store interface{ Save() int }

type cg03Mem struct{}
type cg03SQL struct{}
type cg03Wrong struct{}

func (cg03Mem) Save() int { // @site mem_save
	return 1
}

func (cg03SQL) Save() int { // @site sql_save
	return 2
}

func (cg03Wrong) Save(extra int) int { // @site wrong_save
	return extra
}

func Cg03InterfaceDispatch(s cg03Store) int {
	return s.Save() // @site call_site
}
