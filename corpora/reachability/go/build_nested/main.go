package main

import "proof/fixture/dep"

type W struct{}
type I interface{ M(A, dep.Bag[int]) }

func Invoke(x I) { x.M(nil, nil) }
func main()      { Invoke(W{}) }
