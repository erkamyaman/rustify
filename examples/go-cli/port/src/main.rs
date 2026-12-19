//! Rust port of ../main.go: the same arguments, output and exit statuses.

use std::process::exit;

fn fail(code: i32, message: String) -> ! {
    eprintln!("calc: {message}");
    exit(code)
}

fn operand(text: &str) -> i64 {
    text.parse()
        .unwrap_or_else(|_| fail(2, format!("{text:?} is not an integer")))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        fail(2, "usage: calc add|sub|mul|div A B".into());
    }
    let command = args[0].as_str();
    if !["add", "sub", "mul", "div"].contains(&command) {
        fail(2, format!("unknown command {command:?}"));
    }
    let (a, b) = (operand(&args[1]), operand(&args[2]));
    let result = match command {
        "add" => a.wrapping_add(b),
        "sub" => a.wrapping_sub(b),
        "mul" => a.wrapping_mul(b),
        _ if b == 0 => fail(1, "division by zero".into()),
        _ => a.wrapping_div(b),
    };
    println!("{result}");
}
