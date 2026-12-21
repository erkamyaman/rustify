## Rustify 0.4.0 for Apple Silicon

Rustify follows your Mac’s appearance by default. Choose **Settings → Display → Appearance** to keep it in Light or Dark mode. Your existing font preferences carry over.

- See which commands, flags and routes still need recorded cases after a CLI or HTTP replay.
- Save a Markdown report with the verdict, commit, comparison rules and remaining gaps.
- Check available disk space before copying a project.
- Use the bundled Rust Anything 6.3.0 CLI for local assessments. Pro scoring remains optional.

### Install and verify

**Rustify 0.4.0 is ad hoc signed.** It has no Apple Developer ID signature or notarization. macOS may block it. If you need a notarized build, wait for a future release.

Download **Rustify-0.4.0-macOS-arm64.zip** and **SHA256SUMS** from this release. In the download directory, run the following commands.

```sh
shasum -a 256 -c SHA256SUMS
ditto -x -k Rustify-0.4.0-macOS-arm64.zip .
codesign --verify --deep --strict Rustify.app
```

These checks verify file integrity only. Move Rustify.app to Applications. Install Git, Rust with Cargo, Clippy and rustfmt, and your project runtime. Use trusted projects and disposable inputs. Your coding tool may send data to its provider and incur charges.

[Desktop guide](https://rustanything.ai/docs/guides/rustify) · [Changelog](https://github.com/erkamyaman/rustify/blob/v0.4.0/CHANGELOG.md)
