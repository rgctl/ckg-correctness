// @contract CG-07_REFLECTION_DYNAMIC_CALL
// @constructs reflect_method_call
// @assert CALL_EDGE(reflect_call, ping_decl)
// @assert NO_CALL_EDGE(reflect_call, decoy_decl)
package cpgspec

import "reflect"

type cg07Service struct{}

func (cg07Service) Ping() int { // @site ping_decl
	return 1
}

func (cg07Service) Decoy() int { // @site decoy_decl
	return 2
}

func Cg07ReflectionDynamicCall() int {
	out := reflect.ValueOf(cg07Service{}).MethodByName("Ping").Call(nil) // @site reflect_call
	return int(out[0].Int())
}
