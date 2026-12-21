# Security policy

## Report a vulnerability

[Report privately on GitHub](https://github.com/erkamyaman/rustify/security/advisories/new) or email [hello@rustanything.ai](mailto:hello@rustanything.ai). Please keep vulnerabilities out of public issues and discussions.

Include the Rustify version or commit, OS, architecture, Rust Anything version, selected mode and coding tool. Describe the impact and the smallest steps that reproduce it using disposable data. Redact credentials, personal paths and proprietary code. Recordings, agent prompts and logs can contain sensitive inputs and outputs.

## Scope

Examples include running a command before approval, writing outside the intended project copy, exposing credentials or showing a successful verification after replay failed. For a problem reproducible directly in the CLI, see [Rust Anything security reporting](https://github.com/erkamyaman/rust-anything/security/policy).

## Running Rustify safely

Use the [latest stable release](https://github.com/erkamyaman/rustify/releases/latest). Check the ZIP against its published SHA256SUMS. Before opening the app, verify its Developer ID signature and notarization with `spctl --assess --type execute -vv /Applications/Rustify.app`. Expect `accepted` and `source=Notarized Developer ID`.

A Git copy separates files but does not sandbox execution. Workloads, build scripts, generated binaries and agents run with your permissions. Use trusted projects and disposable services. Even **Task only** runs the original command. Review your provider settings before sending code or diagnostics. Remove old run folders when you no longer need them.
