# rsemu-dev-bcm2835

[![CI](https://github.com/rsemu/rsemu-dev-bcm2835/actions/workflows/ci.yml/badge.svg)](https://github.com/rsemu/rsemu-dev-bcm2835/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rsemu-dev-bcm2835.svg)](https://crates.io/crates/rsemu-dev-bcm2835)
[![docs.rs](https://img.shields.io/docsrs/rsemu-dev-bcm2835)](https://docs.rs/rsemu-dev-bcm2835)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Broadcom BCM2835 (Raspberry Pi Zero) peripherals and boards for the rsemu emulator.

Part of [rsemu](https://github.com/rsemu/rsemu), a multiplatform emulator in
pure Rust built bottom-up on a generic framework. rsemu is split into one
crate per family (CPU cores, device families, buses, host frontends), each in
its own repository under [github.com/rsemu](https://github.com/rsemu), so a
program can depend on exactly the parts it runs. `rsemu` itself is the CLI and
browser frontend over all of them.

## Using it

Add these dependencies to `Cargo.toml`.

```toml
[dependencies]
rsemu-core = "0.2"
rsemu-dev-bcm2835 = { version = "0.2", features = ["dev-bcm2835"] }
```

Put this in `src/main.rs` and run `cargo run` to check the registered classes.

```rust
use rsemu_core::machine::Catalog;

fn main() -> rsemu_core::Result<()> {
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog)?;
    assert!(catalog.registry().get("bcm2835.gpio").is_some());
    Ok(())
}
```

Component features include `dev-bcm2835`, `dev-bcm2836-local`, `machine-raspi0`,
`machine-seedsigner`, `machine-raspi02w`, `machine-raspi02w-arm32` and
`machine-seedsigner-pi02w`.
The [Zero 2 W](docs/platforms/raspi02w.md) has separate machines for
AArch64 at EL1 (`raspi02w`) and an AArch32 subset in SVC mode
(`raspi02w-arm32`). The latter also has a `seedsigner-pi02w` variant with
the Waveshare 1.3″ LCD HAT. Supply a 32-bit kernel through the media
slot or a FAT boot partition on the SD drive.

```sh
rsemu run seedsigner-pi02w --console console --media kernel=kernel7.img --window
rsemu run seedsigner-pi02w --console console --drive sd=card.img --window
```

On the SeedSigner OS 0.8.8 `pi02w` image, Linux starts all four cores
and selects `/init`. Userspace stops with `SIGILL` on the default CPU and
`SIGSEGV` on the optional integer SIMD preset. Neither reaches the HAT
display. See the [boot test and limitations](docs/platforms/raspi02w.md#verification).

The default features are `std` and `dev-bcm2835`. See [Cargo.toml](Cargo.toml)
for the full feature list. For a `no_std` build with `alloc`, set
`default-features = false` on both dependencies and keep the component features
you need.

The rsemu dependencies declared by this crate are `rsemu-core`, `rsemu-bus`,
`rsemu-cpu-arm`, `rsemu-dev-platform`, `rsemu-dev-storage`,
`rsemu-dev-display`, `rsemu-dev-periph`, `rsemu-dev-usb`.

## Developing

Clone [rsemu-dev](https://github.com/rsemu/rsemu-dev) and run these commands
from its root.

```sh
./clone-all.sh
cd crates/rsemu-dev-bcm2835
cargo test --all-features
```

The script checks out the crates side by side and writes
`crates/.cargo/config.toml`. Run Cargo inside the crate directory to use
the local dependencies. Each checkout has its own Git history.

See [the project guidelines](https://github.com/rsemu/rsemu/blob/master/CLAUDE.md)
for design rules, source provenance and commit conventions.

## License

MIT. See [LICENSE](LICENSE).

## ARM1176 translation

Enable `machine-raspi0,cpu-arm-aprofile-lift,jit-x86` on x86-64 or
`machine-raspi0,cpu-arm-aprofile-lift,jit-arm64` on AArch64. Set the
board parameter `engine` to `jit-host` for native execution or `jit`
for the portable IR engine. The default is `interp`. The same parameter
applies to `machine-seedsigner`. ARM and Thumb-1 arithmetic and ARMv6
media operations can run as translated blocks. Other instructions fall
back to the interpreter.
