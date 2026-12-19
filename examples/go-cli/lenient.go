//go:build lenient

package main

// A deliberately wrong build for the replay demo: it prints the same errors but
// reports success, the bug a port that ignores exit codes would have.
const errorStatus = 0
