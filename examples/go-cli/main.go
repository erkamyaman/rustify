// wordstat prints how many words and letters its arguments hold.
// Invalid use prints an error to standard error and exits with status 2.
package main

import (
	"fmt"
	"os"
	"strings"
	"unicode"
)

func main() {
	args := os.Args[1:]
	if len(args) == 0 {
		fail("usage: wordstat WORD...")
	}
	words, letters := 0, 0
	for _, a := range args {
		if strings.HasPrefix(a, "-") {
			fail(fmt.Sprintf("wordstat: unknown option %s", a))
		}
		words += len(strings.Fields(a))
		for _, r := range a {
			if unicode.IsLetter(r) {
				letters++
			}
		}
	}
	fmt.Printf("words=%d letters=%d\n", words, letters)
}

func fail(msg string) {
	fmt.Fprintln(os.Stderr, msg)
	os.Exit(errorStatus)
}
