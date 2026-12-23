//! An A32 guest draws a pixel on the Waveshare HAT and polls its switches.
//! Separate opt-in tests boot a public SD image to its home screen, and
//! sign a transaction with it.
//! Addresses are the BCM2837 equivalents of tests/seedsigner_board.rs,
//! commands from Sitronix's ST7789VW datasheet §9.
#![cfg(all(feature = "machine-seedsigner-pi02w", feature = "std"))]

use rsemu_core::clock::GlobalTime;
use rsemu_core::host::display::{Scanout, Surface};
use rsemu_core::machine::{Catalog, Machine};
use rsemu_core::space::MemAttrs;
use rsemu_core::value::Width;
use rsemu_dev_display::lcd::panel_display::capture;

mod qr;
mod ur;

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

/// A throwaway wallet made for this test: sixteen bytes of entropy
/// (`lecture income youth doll stone sweet shoulder regret match hip
/// recall nature`, fingerprint f6c27e6b) and what BIP-32, BIP-84 and
/// BIP-173 make of it, derived on the host.
const ENTROPY: [u8; 16] = [
    0x7f, 0x0e, 0x53, 0xfd, 0xa0, 0x5d, 0x65, 0xb7, 0x71, 0xbd, 0xa5, 0x88, 0xcd, 0x7e, 0xcd, 0xc9,
];
/// m/84'/0'/0'/0/0, /0/1 and /0/3.
const RECEIVE_0: &str = "bc1q57sk0szfdzq8pthfx7dqq9dh5e358rq0zxay5g";
const RECEIVE_1: &str = "bc1qzywfr6yg5k3hgygp0huwfhlgenpv5s205w5ada";
const RECEIVE_3: &str = "bc1qagks9wyj5vp7a6gnysmswyk2cut00q2z2rz47w";
/// A PSBT spending an invented 150,000 sat output of /0/0: 100,000 to a
/// stranger, 49,000 back to /1/0, both keys with their derivations.
const UNSIGNED: &str = "\
70736274ff01007102000000013ff541a2a7ecb5332bbaf6727077fc1db3ed7895a2da48420b0fcdda0f995cdb01000000\
00fdffffff02a086010000000000160014bafcb11ca411bb100d64294c07113c603c25e05a68bf00000000000016001429\
8f7efb8a9d84d174ee5f88ebf60d6e57aa5a72000000000001011ff049020000000000160014a7a167c049688070aee937\
9a0015b7a663438c0f2206028e22ec09b02e8ed8f91cfaae87943cedfbe83a2b2d0d83306e7b1f9c9121317a18f6c27e6b\
54000080000000800000008000000000000000000000220202da3e0b92245be5e5e71186c5b7430ab97ec4c544fb764f78\
946a4e332d18100b18f6c27e6b540000800000008000000080010000000000000000";
/// The same transaction as the application returns it: trimmed to the
/// one partial signature, which is RFC 6979's for that key and BIP-143's
/// digest. Checked on the host with a second BIP-32 derivation and
/// OpenSSL's ECDSA; it is SIGHASH_ALL and low-S.
const SIGNED: &str = "\
70736274ff01007102000000013ff541a2a7ecb5332bbaf6727077fc1db3ed7895a2da48420b0fcdda0f995cdb01000000\
00fdffffff02a086010000000000160014bafcb11ca411bb100d64294c07113c603c25e05a68bf00000000000016001429\
8f7efb8a9d84d174ee5f88ebf60d6e57aa5a7200000000002202028e22ec09b02e8ed8f91cfaae87943cedfbe83a2b2d0d\
83306e7b1f9c9121317a47304402204511a0e71ce0ff4a8acc27eef3088b36de0f04f6ef6538454c08e9bad0c68dd00220\
0ad1dd8d97b454a809101755d4f1dd6c5da7701da8a7df7c0e72006380d29c1001000000";

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_tests_own_qr_codes_and_urs_read_back() {
    for len in [0, 16, 42, 150, 335, 420] {
        let text: Vec<u8> = (0..len).map(|i| b'0' + (i * 7 % 75) as u8).collect();
        let code = qr::encode(&text);
        assert_eq!(qr::decode(&code).as_deref(), Some(&text[..]));
        let (side, rgb) = (480, qr::picture(&code, 480));
        let dark = |x: u32, y: u32| rgb[((y * side + x) * 3) as usize] == 0;
        let scale = side / (code.n as u32 + 8);
        let margin = (side - scale * (code.n as u32 + 8)) / 2 + 2 * scale;
        let inner = side - 2 * margin;
        let got = qr::read(inner, 2, |x, y| dark(x + margin, y + margin));
        assert_eq!(got.as_deref(), Some(&text[..]), "{len} bytes as a picture");
        // One wrong module is a redraw caught half-way, not a code.
        let mut torn = code.clone();
        let last = torn.dark.len() - 1;
        torn.dark[last] ^= true;
        assert_eq!(qr::decode(&torn), None);
    }
    let unsigned = unhex(UNSIGNED);
    let parts = ur::parts("crypto-psbt", &unsigned, 150);
    assert_eq!(parts.len(), 2);
    // As Blockchain Commons' reference encoder writes this part.
    assert!(
        parts[0].starts_with("UR:CRYPTO-PSBT/1-2/LPADAOCFADCYCYVLRNAODSHDLGHKADCHJOJKIDJYZMADAE")
    );
    assert!(parts[1].ends_with("LAADAEAEAEAEAEAEAEAENNJNFNUT"));
    assert_eq!(ur::join("crypto-psbt", [parts[1].as_str()]), None);
    let texts = parts.iter().map(String::as_str);
    assert_eq!(ur::join("crypto-psbt", texts), Some(unsigned));
}

/// The HAT's picture and what a test does with it.
struct Bench<S: Scanout> {
    machine: Machine,
    screen: S,
    keys: std::sync::Arc<rsemu_dev_periph::keypad::Keys>,
    scene: std::sync::Arc<rsemu_dev_periph::camera::scene::Scene>,
}

impl<S: Scanout> Bench<S> {
    fn run(&mut self, millis: u64) {
        self.machine
            .run_for(GlobalTime::from_nanos(millis * 1_000_000))
            .unwrap();
    }

    fn picture(&self) -> Vec<[u8; 3]> {
        let mut s = Surface::for_scanout(&self.screen);
        self.screen.capture(&mut s);
        let s = &s;
        (0..240)
            .flat_map(|y| (0..240).map(move |x| s.get(x, y).unwrap()))
            .collect()
    }

    /// Whether a selected button is showing: the application's orange.
    fn menu(&self) -> bool {
        let orange = |p: &&[u8; 3]| p[0] > 200 && (120..190).contains(&p[1]) && p[2] < 60;
        self.picture().iter().filter(orange).count() > 3_000
    }

    fn tap(&mut self, key: &str) {
        assert!(self.keys.press(key, true));
        self.run(120);
        assert!(self.keys.press(key, false));
        self.run(380);
    }

    /// A tap, then until the picture has changed and come to rest. Three
    /// guest seconds at most: a list scrolls its long entries for ever.
    fn step(&mut self, key: &str) {
        let before = self.picture();
        self.tap(key);
        let mut last = self.picture();
        for _ in 0..15 {
            self.run(200);
            let now = self.picture();
            if now == last && now != before {
                return;
            }
            last = now;
        }
    }

    /// Opens the scanner under the selection and holds `codes` up to it in
    /// turn, 400 ms each, until the application leaves for a menu.
    fn scan(&mut self, codes: &[&[u8]], what: &str) {
        let pictures: Vec<Vec<u8>> = codes
            .iter()
            .map(|text| qr::picture(&qr::encode(text), 480))
            .collect();
        self.tap("press");
        let mut left = false;
        for rgb in pictures.iter().cycle().take(50) {
            let image = rsemu_dev_periph::camera::Image::rgb888(480, 480, rgb.clone());
            self.scene.show(Some(image.expect("a picture")));
            self.run(400);
            let menu = self.menu();
            if left && menu {
                self.scene.show(None);
                return;
            }
            left |= !menu;
        }
        panic!("the scanner did not read {what}");
    }

    /// The QR code the display shows, if it shows a whole one.
    fn code(&self) -> Option<String> {
        let picture = self.picture();
        let dark = |x: u32, y: u32| picture[(y * 240 + x) as usize].iter().all(|&c| c < 30);
        qr::read(240, 2, dark).and_then(|text| String::from_utf8(text).ok())
    }
}

/// A wallet's working day: a seed scanned as a CompactSeedQR, a PSBT
/// scanned as a two-part animated UR, reviewed and signed, the signed
/// PSBT read back off the display's animated QR code, an address checked
/// against the seed, and the first receive addresses listed. Some sixty
/// guest seconds, of which the scanner's are the slowest.
#[test]
#[ignore = "requires RSEMU_RASPI02W_IMAGE pointing to SeedSigner OS 0.8.8 pi02w"]
fn seedsigner_os_signs_a_psbt_and_knows_its_addresses() {
    let (machine, screen, keys, scene) = card();
    let mut bench = Bench {
        machine,
        screen,
        keys,
        scene,
    };
    bench.run(15_000);
    assert!(bench.menu(), "no home screen");

    // Home has Scan selected. The seed, then Done.
    bench.scan(&[&ENTROPY], "the CompactSeedQR");
    bench.step("press");

    // The seed's menu has Scan transaction selected.
    let unsigned = ur::parts("crypto-psbt", &unhex(UNSIGNED), 150);
    let codes: Vec<&[u8]> = unsigned.iter().map(String::as_bytes).collect();
    bench.scan(&codes, "the PSBT");
    // Review transaction, its arithmetic, the recipient, the change the
    // application found to be its own, and Approve.
    for _ in 0..4 {
        bench.step("press");
    }
    bench.tap("press");
    let mut shown = std::collections::BTreeSet::new();
    let mut signed = None;
    for _ in 0..300 {
        bench.run(50);
        if let Some(text) = bench.code() {
            shown.insert(text);
            signed = ur::join("crypto-psbt", shown.iter().map(String::as_str));
            if signed.is_some() {
                break;
            }
        }
    }
    let signed = signed.unwrap_or_else(|| panic!("no signed PSBT in {shown:#?}"));
    assert_eq!(signed, unhex(SIGNED), "not the signature expected");
    bench.step("press");
    assert!(bench.menu(), "not back home");

    // Tools, Verify address: the fourth receive address, for the seed in
    // memory. The application searches and names the index.
    bench.step("down");
    bench.step("press");
    for _ in 0..4 {
        bench.step("down");
    }
    bench.scan(&[RECEIVE_3.as_bytes()], "the address");
    bench.tap("press");
    let verified = |p: &[[u8; 3]]| {
        let green = |p: &&[u8; 3]| p[1] > 150 && p[0] < 120 && p[2] < 140;
        p.iter().filter(green).count() > 300
    };
    let mut waited = 0;
    while !verified(&bench.picture()) {
        assert!(waited < 15_000, "the address was not verified");
        bench.run(250);
        waited += 250;
    }
    bench.step("press");
    assert!(bench.menu(), "not back home");

    // Tools, Address explorer, the seed, Native Segwit, Receive addresses,
    // and the first two as QR codes.
    bench.step("down");
    bench.step("press");
    for _ in 0..3 {
        bench.step("down");
    }
    for _ in 0..4 {
        bench.step("press");
    }
    for (index, address) in [RECEIVE_0, RECEIVE_1].into_iter().enumerate() {
        bench.tap("press");
        let mut shown = None;
        // The brightness hint covers the code for its first 1.2 seconds.
        for _ in 0..40 {
            bench.run(250);
            shown = bench.code();
            if shown.is_some() {
                break;
            }
        }
        assert_eq!(shown.as_deref(), Some(address), "receive address {index}");
        bench.tap("press");
        bench.tap("down");
    }
    assert_eq!(bench.machine.requested_resets(), 0);
}
