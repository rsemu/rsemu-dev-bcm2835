# Raspberry Pi Zero 2 W

[`raspi02w`](../../machines/raspi02w.machine) models the RP3A0's four Cortex-A53
cores and 512 MiB SDRAM. Enable `machine-raspi02w` in this crate and call
`rsemu_dev_bcm2835::register` on the catalog. The board accepts an
**uncompressed AArch64 image entered at EL1**.

```sh
rsemu run raspi02w --media kernel=kernel8.img
rsemu run raspi02w --drive sd=card.img
```

The current [Cortex-A53 core](https://github.com/rsemu/rsemu-cpu-arm/tree/master/src/a64)
implements AArch64 at EL1 and EL0. AArch32, EL2 and EL3 remain unsupported.
In particular, the SeedSigner OS `pi02w` [boot configuration](https://github.com/SeedSigner/seedsigner-os/blob/e53b517639d04141d18745c8b537d79ea33cb2d1/opt/pi02w/board/boot_config.txt)
requests `zImage` and its [build configuration](https://github.com/SeedSigner/seedsigner-os/blob/e53b517639d04141d18745c8b537d79ea33cb2d1/configs/pi02w_defconfig)
targets 32-bit ARM. **That image cannot run on this model.** The existing
`seedsigner` board still uses the original Zero. This machine has no HAT,
Wi-Fi or Bluetooth model.

## Firmware hand-off

The [boot device](../../src/boot.rs) reads the card's FAT partition. It
performs the ARM hand-off without running VideoCore firmware. The
`kernel`, `dtb`, `config` and `cmdline` media slots each override the
corresponding file. The default board revision is `0x902120`, following
[Raspberry Pi's revision codes](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html#raspberry-pi-revision-codes).

* This machine assumes 64-bit boot. Real Zero 2 W firmware defaults to
  32-bit boot. See Raspberry Pi's [kernel settings and conditional filters](https://www.raspberrypi.com/documentation/computers/config_txt.html).
  The emulated board reads `[pi0]`, `[pi0w]` and `[pi02]` sections.
* The default kernel is `kernel8.img` at `0x80000`. Use `kernel=` and
  `kernel_address=` to override these. A 32-bit request or a recognized
  [ARM zImage header](https://github.com/file/file/blob/master/magic/Magdir/linux)
  produces a diagnostic. Gzip input must be decompressed before loading.
* The default tree is `bcm2710-rpi-zero-2.dtb` with
  `bcm2710-rpi-zero-2-w.dtb` as a fallback. The boot device patches
  memory size, command line, optional initramfs and board identity. It
  reserves the low 256 bytes and sets spin-table release addresses in
  the secondary CPU nodes. Core 0 enters with the DTB address in x0 and
  x1–x3 zero. Without a tree, x0 is zero and no ATAGs are written.
* Cores 1, 2 and 3 wait in the reset stub for a 64-bit entry address in
  `0xe0`, `0xe8` and `0xf0`, respectively. This follows the
  [firmware stub author's description](https://forums.raspberrypi.com/viewtopic.php?start=75&t=137963).
  Each core checks its slot before `WFE`. The current CPU treats `WFE` as
  a hint, so waiting cores keep polling. Reset clears all three slots.

## Memory, clocks and interrupts

The [Zero peripheral map](raspi0.md#the-memory-map) moves from ARM
`0x20000000` to `0x3f000000`. The VC bus window stays at `0x7e000000`,
including for DMA. The four SDRAM bus aliases remain available to USB
and VCHIQ. Both the device tree and the property mailbox use the same
`gpu-mem` split, defaulting to 448 MiB for the ARM cores and 64 MiB for
the VideoCore. As on `raspi0`, I2S, thermal, MPHI and the second power
manager window are storage placeholders.

The [local block](../../src/local.rs) at `0x40000000` implements the
[BCM2836 local peripheral layout](https://datasheets.raspberrypi.com/bcm2836/bcm2836-peripherals.pdf)
(Quad-A7 control, rev 3.4, sections 4.2–4.11). The legacy interrupt
controller's IRQ and FIQ can each target any core. Each core can route its
physical and virtual generic timers and its four mailboxes to IRQ or FIQ.
The shared local timer can interrupt one selected core.

The model runs each core at 998.4 MHz, close to the board's nominal 1 GHz,
to obtain the exact 19.2 MHz generic counter rate with an integer divisor
of 52. The local timer counts both crystal edges at 38.4 MHz. A reload
value of zero is modeled as the full 28-bit interval. The core counter
control and prescaler read back writes, while the generic timers retain
their fixed rate. Writing the local counter does not change the CPUs'
architectural counters. PMU, AXI, secure and hypervisor sources are unwired.

## Verification

`cargo test --all-features --test raspi02w_board` runs synthetic EL1 programs
that check all four cores, timer and mailbox delivery, actual IRQ and FIQ
exception returns, DMA to GPIO and the relocated peripheral addresses.
`cargo test --all-features --lib` covers the synthetic FAT card, DTB edits,
timer scheduling and controller snapshots. A full Linux boot remains
unverified.
