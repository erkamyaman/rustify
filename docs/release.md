## Rustify 0.4.1 for Apple Silicon

**This is a security update.** The app now includes Rust Anything 6.4.0, which fixes seven security issues in the command-line tool. Replace Rustify 0.4.0 with this version. If you also installed Rust Anything yourself, update that copy too.

The rest of the app is the same as in 0.4.0. [Read about the security fixes](https://github.com/erkamyaman/rust-anything/releases/tag/v6.4.0).

### Install and verify

**Rustify 0.4.1 is ad hoc signed.** It has no Apple Developer ID signature or notarization. macOS may block it. If you need a notarized build, wait for a future release.

Download **Rustify-0.4.1-macOS-arm64.zip** and **SHA256SUMS** from this release. In the download directory, run the following commands.

```sh
shasum -a 256 -c SHA256SUMS
ditto -x -k Rustify-0.4.1-macOS-arm64.zip .
codesign --verify --deep --strict Rustify.app
```

These checks verify file integrity only. Move Rustify.app to Applications. Install Git, Rust with Cargo, Clippy and rustfmt, and your project runtime. Use trusted projects and disposable inputs. Your coding tool may send data to its provider and incur charges.

[Desktop guide](https://rustanything.ai/docs/guides/rustify) · [Changelog](https://github.com/erkamyaman/rustify/blob/v0.4.1/CHANGELOG.md)
