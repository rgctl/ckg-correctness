package api

type X struct{}
type Alias = X
type Contract interface{ M(Alias) }
