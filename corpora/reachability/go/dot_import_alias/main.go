package main

import (
	"fmt"
	. "proof/fixture/api"
)

type Worker struct{}

func (Worker) M(Alias) { fmt.Println("Worker.M") }

var _ Contract = Worker{}

func Invoke(c Contract) { c.M(Alias{}) }
func main()             { Invoke(Worker{}) }
