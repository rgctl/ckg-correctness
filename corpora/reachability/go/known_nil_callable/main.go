package main

import "fmt"

func B(x int) { fmt.Println("B") }

func Entry() {
	var f func(int)
	f(1) // @call nil_call
}

func Reassign() {
	var f func(int)
	f = B
	f(1) // @call reassign_call
}

func Set(p *func(int)) { *p = B }

func Escape() {
	var f func(int)
	Set(&f)
	f(1) // @call escape_call
}

func Deferred() {
	var f func(int)
	defer func() {
		f(1) // @call deferred_call
	}()
	f = B
}

func Shadow() {
	nil := B
	f := nil
	f(2) // @call shadow_nil
}

func main() {
	Reassign()
	Escape()
	Deferred()
	Shadow()
}
