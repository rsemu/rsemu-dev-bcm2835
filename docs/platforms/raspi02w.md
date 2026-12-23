# Raspberry Pi Zero 2 W

Both machines model the RP3A0's four Cortex-A53 cores and 512 MiB SDRAM.
Enable the matching feature in this crate and call
`rsemu_dev_bcm2835::register` on the catalog.

| Machine | Cargo feature | Boot state | Default file | Load address |
| --- | --- | --- | --- | --- |
| [`raspi02w`](../../machines/raspi02w.machine) | `machine-raspi02w` | AArch64 EL1 | `kernel8.img` | `0x80000` |
| [`raspi02w-arm32`](../../machines/raspi02w-arm32.machine) | `machine-raspi02w-arm32` | AArch32 SVC | `kernel7.img` | `0x8000` |

```sh
rsemu run raspi02w --console console --media kernel=kernel8.img
rsemu run raspi02w-arm32 --console console --media kernel=kernel7.img
rsemu run raspi02w-arm32 --console console --drive sd=card.img
```

These boards expose `console` and `serial1`. Use `--headless` in place
of `--console console` when neither serial port needs a terminal.

The [AArch64 core](https://github.com/rsemu/rsemu-cpu-arm/tree/master/src/a64)
supports EL1 and EL0. The [AArch32 core](https://github.com/rsemu/rsemu-cpu-arm/tree/master/src/aprofile)
implements A32 and T32 through ARMv7-A with hardware divide, VFPv3-D32,
short-descriptor translation and the Generic Timer, and the Armv8
acquire/release and scalar floating-point additions. AArch32 guests
requiring LPAE are outside this subset. The machines remain in their
initial execution state. Neither supports EL2 or EL3.

`raspi02w-arm32` and `seedsigner-pi02w` run the `cortex-a53-a32-simd`
[CPU preset](https://github.com/rsemu/rsemu-cpu-arm#optional-aarch32-advanced-simd)
on all four cores: the RP3A0's cores have Advanced SIMD, without the
Cryptographic Extension, and a userspace built for them uses it without
probing. `machine-raspi02w-arm32` enables the CPU crate's
`cpu-arm-aprofile-neon` feature for it. Set `cpu-model=cortex-a53-a32` for
the same core without the vector unit, on which vector instructions trap.

```sh
rsemu run raspi02w-arm32 --console console -p cpu-model=cortex-a53-a32 --media kernel=kernel7.img
```

The SeedSigner OS `pi02w` [boot configuration](https://github.com/SeedSigner/seedsigner-os/blob/e53b517639d04141d18745c8b537d79ea33cb2d1/opt/pi02w/board/boot_config.txt)
requests `zImage` and its [build configuration](https://github.com/SeedSigner/seedsigner-os/blob/e53b517639d04141d18745c8b537d79ea33cb2d1/configs/pi02w_defconfig)
targets 32-bit ARM. See [verification](#verification) for how far
that image runs. The existing `seedsigner` board uses the original
Zero. These two bare boards have no HAT, Wi-Fi or Bluetooth model.

## Waveshare HAT

Enable `machine-seedsigner-pi02w` for
[`seedsigner-pi02w`](../../machines/seedsigner-pi02w.machine). It extends
`raspi02w-arm32` and accepts the same `kernel`, `config`, `dtb` and
`cmdline` media slots and `sd` drive.

```sh
rsemu run seedsigner-pi02w --console console --media kernel=kernel7.img --window
rsemu run seedsigner-pi02w --console console --drive sd=card.img --window
```

The 240 × 240 ST7789 display uses SPI0 chip select 0 and GPIO25 for
data/command. Reset and backlight pins remain unwired, as on the
[original Zero HAT](../../machines/seedsigner.machine).
Use the arrow keys and Return for the five-way joystick and 1–3 for
the three buttons. These active-low inputs use GPIO6, 19, 5, 26 and 13
(up, down, left, right and press) and GPIO21, 20 and 16 (keys 1–3).

## Firmware hand-off

The [boot device](../../src/boot.rs) reads the card's FAT partition. It
performs the ARM hand-off without running VideoCore firmware. The
`kernel`, `dtb`, `config` and `cmdline` media slots each override the
corresponding file. The default board revision is `0x902120`, following
[Raspberry Pi's revision codes](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html#raspberry-pi-revision-codes).

Real Zero 2 W firmware defaults to 32-bit boot. Both emulated boards
read `[pi0]`, `[pi0w]` and `[pi02]` sections. Use `kernel=` and
`kernel_address=` to override the filename and load address. See
Raspberry Pi's [kernel settings and conditional filters](https://www.raspberrypi.com/documentation/computers/config_txt.html).
The default device tree is `bcm2710-rpi-zero-2.dtb` with
`bcm2710-rpi-zero-2-w.dtb` as a fallback. The boot device patches memory
size, command line, optional initramfs and board identity, and reserves
the low 256 bytes for the reset stub. Decompress gzip files before loading.

### AArch32

* Core 0 enters the image in ARM state with IRQ and FIQ masked, the MMU
  off, r0 zero, r1 set to the machine type (`0xc42`) and r2 pointing to
  the supplied DTB or a generated ATAG list at `0x100`. Supply a tree
  with the 32-bit platform CPU enable method. The boot device preserves it.
  A card can select a self-decompressing ARM kernel with `kernel=zImage`.
  A 64-bit request or recognized AArch64 Image produces a diagnostic.
* To start a secondary core, write its entry address to local
  [mailbox 3](https://forums.raspberrypi.com/viewtopic.php?t=188643)
  at `0x4000009c`, `0x400000ac` or `0x400000bc` for cores 1, 2 and 3
  respectively. Complete the store and issue
  [`SEV`](https://forums.raspberrypi.com/viewtopic.php?t=209190).
  Each secondary checks its mailbox before `WFE`, clears the entry
  when it wakes, and branches to it with r0 zero.

### AArch64

* Supply an uncompressed image. A 32-bit request or a recognized
  [ARM zImage header](https://github.com/file/file/blob/master/magic/Magdir/linux)
  produces a diagnostic. The boot device sets spin-table release addresses
  in the secondary CPU nodes. Core 0 enters with the DTB address in x0
  and x1–x3 zero. Without a tree, x0 is zero and no ATAGs are written.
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

`cargo test --all-features --test seedsigner_pi02w` runs a synthetic
A32 guest that writes a red pixel to the mounted display over SPI0 and
reads all eight switches through the relocated GPIO registers.

`cargo test --all-features --test raspi02w_arm32` checks masked SVC entry,
all four MPIDRs, mailbox 3 and SEV, physical and virtual timer routing,
an unmasked IRQ and the return from its handler.

`cargo test --all-features --test raspi02w_board` runs synthetic EL1 programs
that check all four cores, timer and mailbox delivery, actual IRQ and FIQ
exception returns, DMA to GPIO and the relocated peripheral addresses.
`cargo test --all-features --lib` covers the synthetic FAT card, DTB edits,
timer scheduling and controller snapshots.

### SeedSigner OS 0.8.8

The opt-in test below boots a RAM-backed copy of the uncompressed
`pi02w` SD image with the default interpreter and the card's kernel,
device tree and command line. Neither UART produced output on this image.
The test checks Linux startup messages in the kernel log after one guest
second, including the 19.20 MHz virtual timer and all four CPUs online.

```sh
RSEMU_RASPI02W_IMAGE=/path/to/seedsigner_os.0.8.8.pi02w.img \
  cargo test --release --no-default-features --features std,machine-seedsigner-pi02w \
  --test seedsigner_pi02w linux_brings_up_all_four_cores -- --ignored --exact
```

A second opt-in test in the same file,
`seedsigner_os_draws_its_home_screen_and_follows_the_joystick`, runs the
image for some twenty guest seconds, a few minutes on four interpreted
cores. Linux detects `mmcblk0: p1`, runs `/init`, and the application
draws its logo on the HAT after about eight and a half guest seconds and
its home screen (Scan, Seeds, Tools, Settings) after about thirteen. The
test checks that the kernel identified the debug architecture
(`hw-breakpoint: found 5 (+1 reserved) breakpoint and 4 watchpoint
registers.`), holds the joystick right and checks that the picture
changes, then goes back to Scan, opens it, and waits for the scanner's
preview to show the green field it put in front of the camera.

```sh
RSEMU_RASPI02W_IMAGE=/path/to/seedsigner_os.0.8.8.pi02w.img \
  cargo test --release --no-default-features --features std,machine-seedsigner-pi02w \
  --test seedsigner_pi02w seedsigner_os_draws_its_home_screen -- --ignored
```

A third, `seedsigner_os_signs_a_psbt_and_knows_its_addresses`, uses the
device as a wallet does, with a throwaway seed and transaction the test
carries as constants. It holds a CompactSeedQR up to the scanner, then a
PSBT for the seed's native-segwit account as a two-part animated
`ur:crypto-psbt`, 400 ms a part; steps through the review screens (the
amounts, the recipient, the change the application recognises as its own)
and approves. The application answers with an animated QR code of its
own, which the test reads off the glass part by part and joins: the
signed PSBT must be the one RFC 6979 and BIP-143 determine for that key,
a signature checked beforehand on the host against a second BIP-32
derivation with OpenSSL's ECDSA. It then scans the seed's fourth receive
address in Tools → Verify address and waits for the green confirmation,
and opens Tools → Address explorer to read the first two receive
addresses back as QR codes. The test writes and reads its QR codes itself
([`tests/qr`](../../tests/qr/mod.rs), [`tests/ur`](../../tests/ur/mod.rs));
a plain `cargo test` checks those two against each other without an
image. Some sixty guest seconds, just under ten minutes on a busy host.

```sh
RSEMU_RASPI02W_IMAGE=/path/to/seedsigner_os.0.8.8.pi02w.img \
  cargo test --release --no-default-features --features std,machine-seedsigner-pi02w \
  --test seedsigner_pi02w seedsigner_os_signs -- --ignored
```

With `cpu-model=cortex-a53-a32` the first userspace process executes an
Advanced SIMD instruction in its dynamic loader and dies with `SIGILL`.

Driven by hand past those tests, the image's whole interface works: Seeds
(a new seed from fifty dice rolls, whose twelve words and fingerprint match
BIP-39 and BIP-32 computed on the host; the backup check; xpub export as
a QR code), Tools, Settings (including a change of language), the I/O
test with its camera capture, and Scan, which decodes a SeedQR held in
front of the camera and arrives at the same fingerprint. Scan takes a
PSBT as one Base64 QR code, as an animated `ur:crypto-psbt`, as Specter's
`pMofN` parts and as BBQr (`B$ZP`); all four lead to the same signature.

A new seed from the camera (Tools → New seed) wants fifty preview frames
that differ from one another before it will take its picture, which a
sensor's noise gives it and a still scene does not: the counter stays at
1/50 in front of a fixed picture and at 0/50 in front of none. Change the
scene as the frames go by and it fills in about seven guest seconds;
the still it then takes becomes twelve words.

### Camera

This image uses the same camera stack as the Zero's: picamera over the
kernel's VCHIQ driver to the firmware's MMAL service, for which
[`bcm2835.vchiq`](../../src/vchiq/mod.rs) stands in
([raspi0.md](raspi0.md)). Two things differ on this board. The kernel's
VCHIQ driver, bound here to `brcm,bcm2836-vchiq`, aligns a bulk transfer's
edges to 64-byte cache lines where the Zero's uses 32, so the machine sets
the device's `cache-line-size` to 64; with 32 every frame arrived with its
first and last partial line in the wrong place and the application showed
a black preview. And this application's I/O test starts a preview, for
which picamera reads `MMAL_PARAMETER_DISPLAYREGION` back from
`ril.video_render`; the device answers it.
