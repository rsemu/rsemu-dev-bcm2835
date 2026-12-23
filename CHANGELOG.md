# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

`rsemu-dev-bcm2835` was split out of [`rsemu`](https://github.com/rsemu/rsemu) after
rsemu 0.0.29. For the history of this code before 0.1.0, see
[rsemu's changelog](https://github.com/rsemu/rsemu/blob/master/CHANGELOG.md).

## [Unreleased]
## [0.2.12](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.11...v0.2.12) - 2026-12-23

### Added

- *(bcm2835)* show the camera in SeedSigner OS on the Zero 2 W

### Other

- require the rsemu-cpu-arm release with the Cortex-A53 debug registers
## [0.2.11](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.10...v0.2.11) - 2026-12-21

### Added

- *(bcm2835)* run the AArch32 Zero 2 W on a Cortex-A53 with Advanced SIMD

### Other

- *(bcm2835)* boot SeedSigner OS to its home screen on the Zero 2 W
## [0.2.10](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.9...v0.2.10) - 2026-12-20

### Added

- *(bcm2835)* offer the optional AArch32 integer SIMD preset

### Fixed

- *(bcm2835)* require the ARM debug ID registers for Pi Zero 2 W boot

### Other

- require the AArch32 SIMD release for Zero 2 W
- *(bcm2835)* select a serial port in Zero 2 W run examples
- *(bcm2835)* record the optional SIMD userspace boot limit
- *(bcm2835)* verify Linux SMP startup on a Zero 2 W SD image
## [0.2.9](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.8...v0.2.9) - 2026-12-20

### Added

- *(bcm2835)* add the Waveshare HAT to the AArch32 Zero 2 W
- *(bcm2835)* boot the Pi Zero 2 W in AArch32 on four Cortex-A53 cores

### Other

- require the AArch32 timer and Cortex-A53 CPU release
- *(bcm2835)* restore an asserted AArch32 timer before routing its IRQ
- *(bcm2835)* track the cpu.arm v8 chunk header on the Pi Zero
## [0.2.8](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.7...v0.2.8) - 2026-12-20

### Added

- *(bcm2835)* enable ARM1176 translation on raspi0 and derived boards

### Other

- require the ARM release with A-profile translation
## [0.2.7](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.6...v0.2.7) - 2026-12-20

### Added

- *(machine)* boot a Raspberry Pi Zero 2 W at AArch64 EL1
- *(bcm2836)* route per-core interrupts and relocate DMA peripherals
## [0.2.6](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.5...v0.2.6) - 2026-12-20

### Fixed

- *(raspi0)* pass the board seed to the hardware RNG
## [0.2.5](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.4...v0.2.5) - 2026-12-13

### Other

- build sibling crates only for components that need them
- publish releases using crates.io trusted publishing
- import split crates directly in BCM2835
- align contributor guidance with the split repositories
- show a runnable catalog example and the local checkout layout
## [0.2.4](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.3...v0.2.4) - 2026-12-13

### Added

- *(machine)* register the family version with the catalog
- expose the crate version for snapshot metadata

### Other

- require rsemu-core 0.2.3 for versioned registration
## [0.2.3](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.2...v0.2.3) - 2026-12-13

### Other

- move to rsemu-cpu-arm 0.4 and rsemu-cpu-x86 0.4
## [0.2.2](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.1...v0.2.2) - 2026-12-12

### Other

- move to rsemu-cpu-arm 0.3 and rsemu-cpu-x86 0.3
## [0.2.1](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.2.0...v0.2.1) - 2026-12-12

### Other

- point links that left with the split at their homes
- move the SeedSigner board test from rsemu
- move the raspi0 board test and its programs from rsemu
- point the usage snippet at the 0.2 series
## [0.2.0](https://github.com/rsemu/rsemu-dev-bcm2835/compare/v0.1.0...v0.2.0) - 2026-12-11

### Other

- start the 0.2 series with rsemu-core 0.2
- ask for every rsemu crate at 0.2
## [0.1.0](https://github.com/rsemu/rsemu-dev-bcm2835/releases/tag/v0.1.0) - 2026-12-09

### Added

- First release as a crate of its own, split out of [rsemu](https://github.com/rsemu/rsemu) (`docs/split/design.md`, Phase B). The code's history is rsemu's: see its changelog.
