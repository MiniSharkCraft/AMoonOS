# Repository Guidelines

## Project Structure & Module Organization
`bootloader/boot.asm` contains the BIOS entry path. `kernel/` is the main Rust `no_std` kernel, with core modules in `kernel/src/` such as `main.rs`, `vga.rs`, `idt.rs`, `paging.rs`, and `heap.rs`. `uefi_loader/` contains the separate UEFI loader in `uefi_loader/src/main.rs`. Top-level build outputs go to `build/`, while per-crate artifacts are generated under `kernel/target/` and `uefi_loader/target/`.

Prefer editing source files under `kernel/src/` and `uefi_loader/src/`. The duplicate subtree `kernel/src/src/` appears to be stale output or copied sources and should not be treated as the canonical implementation.

## Build, Test, and Development Commands
Use the top-level `Makefile` for normal development:

- `make`: build the BIOS boot image at `build/amoonos.img`.
- `make run`: build and boot the image in QEMU.
- `make debug`: run QEMU with a GDB stub on `:1234`.
- `make iso`: build the UEFI ISO image for Ventoy or OVMF testing.
- `make clean`: remove generated artifacts.

For focused work, build components directly:

- `cd kernel && cargo build --target x86_64-amoonos.json --release`
- `cd uefi_loader && cargo build --release`

## Coding Style & Naming Conventions
Follow Rust 2021 defaults and keep kernel code `no_std`-safe. Use 4 spaces for Rust indentation and keep modules, files, and functions in `snake_case`. Types and traits should use `CamelCase`; constants should use `SCREAMING_SNAKE_CASE`. Keep unsafe blocks small and explain hardware assumptions with short comments. In assembly, keep labels descriptive and preserve the current low-level, comment-heavy style.

No formatter or linter is wired into the repo today, so contributors should run `cargo fmt` in Rust crates when possible and keep assembly formatting consistent with surrounding code.

## Testing Guidelines
There is no automated test suite yet. Treat `make`, `make run`, and `make iso` as the minimum validation path for BIOS and UEFI changes. For kernel changes, verify boot success, shell input, and serial/framebuffer output in QEMU. If you add tests later, keep them crate-local and name them after the feature being validated, such as `paging_maps_kernel_space`.

## Commit & Pull Request Guidelines
Git history is not available in this workspace snapshot, so use short imperative commit messages such as `kernel: initialize heap before shell` or `uefi: validate ELF segments`. Keep commits scoped to one subsystem. Pull requests should summarize the boot path affected, list validation commands run, and include screenshots or serial logs for visible boot, shell, or framebuffer changes.
