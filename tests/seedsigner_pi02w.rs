//! An A32 guest draws a pixel on the Waveshare HAT and polls its switches.
//! Separate opt-in tests boot a public SD image to its home screen.
//! Addresses are the BCM2837 equivalents of tests/seedsigner_board.rs,
//! commands from Sitronix's ST7789VW datasheet §9.
#![cfg(all(feature = "machine-seedsigner-pi02w", feature = "std"))]

use rsemu_core::clock::GlobalTime;
use rsemu_core::host::display::{Scanout, Surface};
use rsemu_core::machine::{Catalog, Machine};
use rsemu_core::space::MemAttrs;
use rsemu_core::value::Width;
use rsemu_dev_display::lcd::panel_display::capture;

fn kernel() -> Vec<u8> {
    // llvm-mc -triple=armv8a-none-eabi. Each word at 0x8100 holds a
    // command or a data byte (+0x100). 0x200 terminates the stream.
    let mut words: Vec<u32> = vec![
        0xe3a0_0000, // mov r0,#0
        0xe343_0f20, // movt r0,#0x3f20         GPIO
        0xe280_1901, // add r1,r0,#0x4000       SPI0
        0xe3a0_2c81, // mov r2,#0x8100
        0xe3a0_3902, // mov r3,#0x8000
        0xe580_3008, // str r3,[r0,#8]          GPIO25 output
        0xe3a0_30b0, // mov r3,#0xb0
        0xe581_3000, // str r3,[r1]             CLEAR | TA
        0xe3a0_3402, // mov r3,#(1<<25)
        0xe492_4004, // next: ldr r4,[r2],#4
        0xe354_0c02, // cmp r4,#0x200
        0x0a00_0006, // beq done
        0xe314_0c01, // tst r4,#0x100
        0x0580_3028, // streq r3,[r0,#0x28]     GPCLR0
        0x1580_301c, // strne r3,[r0,#0x1c]     GPSET0
        0xe204_40ff, // and r4,r4,#255
        0xe581_4004, // str r4,[r1,#4]          FIFO
        0xe591_5004, // ldr r5,[r1,#4]
        0xeaff_fff5, // b next
        0xe3a0_3000, // done: mov r3,#0
        0xe581_3000, // str r3,[r1]
        0xe3a0_2a02, // mov r2,#0x2000
        0xe590_3034, // poll: ldr r3,[r0,#0x34] GPLEV0
        0xe582_3000, // str r3,[r2]
        0xeaff_fffc, // b poll
    ];
    words.resize(0x100 / 4, 0);
    words.extend([
        0x11, 0x3a, 0x155, 0x21, // SLPOUT, COLMOD RGB565, INVON
        0x2a, 0x100, 0x10a, 0x100, 0x10a, // CASET x=10
        0x2b, 0x100, 0x114, 0x100, 0x114, // RASET y=20
        0x2c, 0x1f8, 0x100, // RAMWR pure red
        0x29, 0x200, // DISPON, end
    ]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn poll(m: &mut Machine) -> u64 {
    m.step_until(m.now().saturating_add(GlobalTime::from_nanos(5_000)))
        .unwrap();
    m.space("mem")
        .unwrap()
        .read(0x2000, Width::U32, MemAttrs::DEBUG)
        .unwrap()
}

#[test]
fn arm32_guest_drives_spi0_and_reads_all_eight_active_low_switches() {
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog).unwrap();
    let entry = catalog.machine("seedsigner-pi02w").unwrap();
    let mut options = catalog.build_options().with_media("kernel", kernel());
    capture::install(&mut options).unwrap();
    let mut machine =
        rsemu_core::machine::build(entry.name, entry.source, catalog.registry(), &options).unwrap();
    let screen = capture::take(&options.realize.hosts).unwrap();
    let keys = rsemu_dev_periph::keypad::keys::get(&options.realize.hosts, "keypad")
        .unwrap()
        .unwrap();
    let buttons = [
        ("up", 6),
        ("down", 19),
        ("left", 5),
        ("right", 26),
        ("press", 13),
        ("key1", 21),
        ("key2", 20),
        ("key3", 16),
    ];
    let mask: u64 = buttons.iter().map(|(_, pin)| 1u64 << pin).sum();
    assert_eq!(poll(&mut machine) & mask, mask);
    let mut s = Surface::for_scanout(&screen);
    screen.capture(&mut s);
    // Anticlockwise mount maps glass (10,20) to screen (20,229).
    assert!(matches!(s.get(20,229), Some([r,0,0]) if r >= 0xf8));
    assert_eq!(s.get(20, 228), Some([0, 0, 0]));
    for (name, pin) in buttons {
        assert!(keys.press(name, true));
        assert_eq!(poll(&mut machine) & mask, mask & !(1u64 << pin), "{name}");
        assert!(keys.press(name, false));
        assert_eq!(poll(&mut machine) & mask, mask, "{name}");
    }
}

/// The card's own kernel, DTB and command line on the default CPU, with
/// the HAT's picture and switches and the scene in front of the camera.
fn card() -> (
    Machine,
    impl Scanout,
    std::sync::Arc<rsemu_dev_periph::keypad::Keys>,
    std::sync::Arc<rsemu_dev_periph::camera::scene::Scene>,
) {
    use rsemu_core::dev::medium;

    let path = std::env::var_os("RSEMU_RASPI02W_IMAGE")
        .expect("set RSEMU_RASPI02W_IMAGE to the uncompressed pi02w SD image");
    let image = std::fs::read(path).expect("read the SD image");
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog).unwrap();
    let entry = catalog.machine("seedsigner-pi02w").unwrap();
    let mut options = catalog.build_options();
    capture::install(&mut options).unwrap();
    medium::install(&options.realize.hosts, "sd", medium::from_bytes(&image)).unwrap();
    drop(image);
    let machine =
        rsemu_core::machine::build(entry.name, entry.source, catalog.registry(), &options).unwrap();
    let screen = capture::take(&options.realize.hosts).unwrap();
    let keys = rsemu_dev_periph::keypad::keys::get(&options.realize.hosts, "keypad")
        .unwrap()
        .unwrap();
    let scene = rsemu_dev_periph::camera::scene::open(&options.realize.hosts, "camera")
        .expect("the camera's scene");
    (machine, screen, keys, scene)
}

/// The kernel log, found in low SDRAM. As on the original Pi Zero, this
/// image gives no UART output by default.
fn kernel_log(machine: &Machine) -> Vec<u8> {
    let mut low = vec![0; 128 << 20];
    machine
        .space("mem")
        .unwrap()
        .read_bytes(0, &mut low, MemAttrs::DEBUG)
        .unwrap();
    let first = b"Booting Linux on physical CPU 0x0";
    let start = low
        .windows(first.len())
        .position(|s| s == first)
        .expect("Linux boot message");
    low[start..low.len().min(start + (1 << 18))].to_vec()
}

fn seen(log: &[u8], marker: &str) -> bool {
    log.windows(marker.len()).any(|s| s == marker.as_bytes())
}

/// This checks Linux SMP bring-up only. See docs/platforms/raspi02w.md
/// for how far the pi02w image gets.
#[test]
#[ignore = "requires RSEMU_RASPI02W_IMAGE pointing to SeedSigner OS 0.8.8 pi02w"]
fn linux_brings_up_all_four_cores() {
    let (mut machine, _, _, _) = card();
    machine
        .run_until(GlobalTime::from_nanos(1_000_000_000))
        .unwrap();
    assert_eq!(machine.requested_resets(), 0);

    let log = kernel_log(&machine);
    assert!(!seen(&log, "Kernel panic"), "early kernel panic");
    for marker in [
        "Machine model: Raspberry Pi Zero 2 W",
        "arch_timer: cp15 timer(s) running at 19.20MHz (virt)",
        "smp: Brought up 1 node, 4 CPUs",
        "VFP support",
    ] {
        assert!(seen(&log, marker), "missing Linux boot message {marker:?}");
    }
}

/// Userspace starts, the application draws its home screen on the HAT, a
/// joystick press moves the selection, and the scanner shows what the camera
/// sees: a field of pure green, through picamera, VCHIQ and MMAL. Some
/// twenty guest seconds on four interpreted cores take several minutes.
#[test]
#[ignore = "requires RSEMU_RASPI02W_IMAGE pointing to SeedSigner OS 0.8.8 pi02w"]
fn seedsigner_os_draws_its_home_screen_and_follows_the_joystick() {
    let (mut machine, screen, keys, scene) = card();
    let at = |machine: &mut Machine, millis: u64| {
        machine
            .run_until(GlobalTime::from_nanos(millis * 1_000_000))
            .unwrap();
        let mut s = Surface::for_scanout(&screen);
        screen.capture(&mut s);
        let s = &s;
        (0..240)
            .flat_map(|y| (0..240).map(move |x| s.get(x, y).unwrap()))
            .collect::<Vec<_>>()
    };
    let lit = |picture: &[[u8; 3]]| picture.iter().filter(|p| **p != [0, 0, 0]).count();

    let home = at(&mut machine, 15_000);
    assert_eq!(machine.requested_resets(), 0);
    let log = kernel_log(&machine);
    assert!(!seen(&log, "Kernel panic"));
    // The kernel's probe of the CP14 debug registers finds an ARMv8 debug
    // architecture with the Cortex-A53's six breakpoints and four watchpoints.
    assert!(
        seen(
            &log,
            "hw-breakpoint: found 5 (+1 reserved) breakpoint and 4 watchpoint registers."
        ),
        "the debug architecture was not identified"
    );
    assert!(!seen(&log, "undefined instruction"));
    // The splash logo lights about a quarter of the glass, the four tiles
    // of the home screen well over half.
    assert!(lit(&home) > 25_000, "{} pixels lit", lit(&home));

    assert!(keys.press("right", true));
    at(&mut machine, 15_200);
    assert!(keys.press("right", false));
    let moved = at(&mut machine, 17_000);
    assert!(lit(&moved) > 25_000);
    assert_ne!(moved, home, "the selection did not move");

    // Back to Scan, and in.
    let (w, h) = (64u32, 48u32);
    let green = (0..w * h).flat_map(|_| [0u8, 255, 0]).collect();
    scene.show(Some(
        rsemu_dev_periph::camera::Image::rgb888(w, h, green).expect("a picture"),
    ));
    let mut now = 17_000;
    for key in ["left", "press"] {
        assert!(keys.press(key, true));
        at(&mut machine, now + 200);
        assert!(keys.press(key, false));
        now += 1_000;
        at(&mut machine, now);
    }
    let mut greens = 0;
    while greens <= 10_000 && now < 30_000 {
        now += 500;
        greens = at(&mut machine, now)
            .iter()
            .filter(|p| p[1] > 200 && p[0] < 60 && p[2] < 60)
            .count();
    }
    assert!(
        greens > 10_000,
        "the scanner shows no camera picture ({greens} green pixels)"
    );
    assert_eq!(machine.requested_resets(), 0);
}
