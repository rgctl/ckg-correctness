package main

import a "proof/fixture/shared"

type I interface{ M(a.T) }

func Invoke(i I) { i.M(a.T{}) }
func main()      { Invoke(W{}) }
