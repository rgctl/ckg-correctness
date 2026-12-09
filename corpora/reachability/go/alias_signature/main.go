package main

import "fmt"

type MyInt = int
type Contract interface{ M(MyInt) }
type Worker struct{}

func (Worker) M(x int)  { fmt.Println("Worker.M") }
func Invoke(c Contract) { c.M(1) }
func main()             { Invoke(Worker{}) }
