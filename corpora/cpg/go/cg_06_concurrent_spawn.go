// @contract CG-06_CONCURRENT_SPAWN
// @constructs go_statement, call_expression
// @assert CALL_EDGE(spawn_site, worker_decl)
// @assert NO_CALL_EDGE(spawn_site, decoy_decl)
package cpgspec

func cg06Worker(ch chan<- int) { // @site worker_decl
	ch <- 1
}

func cg06Decoy(ch chan<- int) { // @site decoy_decl
	ch <- 2
}

func Cg06ConcurrentSpawn() int {
	ch := make(chan int, 1)
	go cg06Worker(ch) // @site spawn_site
	return <-ch
}
