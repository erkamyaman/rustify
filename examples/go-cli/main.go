// Command calc applies one integer operation to two integers.
//
//	calc add|sub|mul|div A B
//
// Success prints the result and exits 0. A wrong argument count, an unknown
// command or a value that is not an integer prints a message on standard error
// and exits 2. Dividing by zero exits 1.
package main

import (
	"fmt"
	"os"
	"strconv"
)

func fail(code int, format string, args ...any) {
	fmt.Fprintf(os.Stderr, "calc: "+format+"\n", args...)
	os.Exit(code)
}

func operand(text string) int {
	n, err := strconv.Atoi(text)
	if err != nil {
		fail(2, "%q is not an integer", text)
	}
	return n
}

func main() {
	if len(os.Args) != 4 {
		fail(2, "usage: calc add|sub|mul|div A B")
	}
	command := os.Args[1]
	if command != "add" && command != "sub" && command != "mul" && command != "div" {
		fail(2, "unknown command %q", command)
	}
	a, b := operand(os.Args[2]), operand(os.Args[3])
	switch command {
	case "add":
		fmt.Println(a + b)
	case "sub":
		fmt.Println(a - b)
	case "mul":
		fmt.Println(a * b)
	case "div":
		if b == 0 {
			fail(1, "division by zero")
		}
		fmt.Println(a / b)
	}
}
