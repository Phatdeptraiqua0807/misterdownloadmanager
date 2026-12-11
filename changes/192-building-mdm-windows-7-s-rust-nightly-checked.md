### Changed

- **Building MDM: Windows 7's Rust nightly checked weekly:** the Windows 7 build needs a pinned Rust nightly. Once a week a workflow builds it for 64-bit and 32-bit Windows 7 with Rust's newest nightly, checks that Windows 7 has every function the programs use and runs the tests; when all pass, it proposes moving the pin, which is merged only after a run on Windows 7 test machines. Nothing changes in the app.
