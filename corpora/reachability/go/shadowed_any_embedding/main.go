package main

import "fmt"

type Contract interface{ any }
type Worker struct{}
type WrongSignature struct{}

func (Worker) Run()            { fmt.Println("Worker.Run") }
func (WrongSignature) Run(int) {}

func Invoke(c Contract) {
	c.Run() // @call run
}

func main() {
	Invoke(Worker{}) // @call invoke
}
