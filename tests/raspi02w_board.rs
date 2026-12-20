//! Synthetic EL1 guests on all four Cortex-A53s, with no firmware binaries.
#![cfg(all(feature = "machine-raspi02w", feature = "std"))]

use rsemu_core::clock::GlobalTime;
use rsemu_core::dt::fdt::FdtWriter;
use rsemu_core::machine::Catalog;
use rsemu_core::machine::Machine;
use rsemu_core::space::MemAttrs;
use rsemu_core::value::Width;

const LOCAL: u64 = 0x4000_0000;
const KERNEL: u64 = 0x8_0000;

fn board(code: &[u32], dtb: bool) -> Machine {
    build(code, dtb).unwrap()
}

fn build(code: &[u32], dtb: bool) -> rsemu_core::Result<Machine> {
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog)?;
    let entry = catalog.machine("raspi02w").unwrap();
    let bytes: Vec<_> = code.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut options = catalog.build_options().with_media("kernel", bytes);
    if dtb {
        let mut writer = FdtWriter::new();
        writer.begin_node("");
        writer.end_node().unwrap();
        options = options.with_media("dtb", writer.finish().unwrap());
    }
    rsemu_core::machine::build(entry.name, entry.source, catalog.registry(), &options)
}

fn run(m: &mut Machine) {
    m.step_until(m.now().saturating_add(GlobalTime::from_nanos(5_000)))
        .unwrap();
}

fn read(m: &Machine, addr: u64) -> u64 {
    m.space("mem")
        .unwrap()
        .read(addr, Width::U32, MemAttrs::DEBUG)
        .unwrap()
}

fn read64(m: &Machine, addr: u64) -> u64 {
    m.space("mem")
        .unwrap()
        .read(addr, Width::U64, MemAttrs::DEBUG)
        .unwrap()
}

fn write(m: &Machine, addr: u64, value: u64) {
    m.space("mem")
        .unwrap()
        .write(addr, Width::U32, value, MemAttrs::DEFAULT)
        .unwrap();
}

fn release(m: &Machine, core: u64) {
    m.space("mem")
        .unwrap()
        .write(0xd8 + 8 * core, Width::U64, KERNEL, MemAttrs::DEFAULT)
        .unwrap();
}

// Save the boot arguments, CPU identity and timer frequency in a per-core
// record. Arm both timers and idle with IRQs and FIQs still masked.
const PROBE: &[u32] = &[
    0xd538_00a5, // mrs x5,mpidr_el1
    0x9240_04a6, // and x6,x5,#3
    0xd284_0007, // mov x7,#0x2000
    0x8b06_18e7, // add x7,x7,x6,lsl #6
    0xa900_04e0, // stp x0,x1,[x7]
    0xa901_0ce2, // stp x2,x3,[x7,#16]
    0xd538_4248, // mrs x8,currentel
    0xa902_20e5, // stp x5,x8,[x7,#32]
    0xd53b_e008, // mrs x8,cntfrq_el0
    0xd538_0009, // mrs x9,midr_el1
    0xa903_24e8, // stp x8,x9,[x7,#48]
    0xd280_028a, // mov x10,#20
    0xd51b_e20a, // msr cntp_tval_el0,x10
    0xd51b_e30a, // msr cntv_tval_el0,x10
    0xd280_002a, // mov x10,#1
    0xd51b_e22a, // msr cntp_ctl_el0,x10
    0xd51b_e32a, // msr cntv_ctl_el0,x10
    0xd503_3fdf, // isb
    0xd503_207f, // wfi
    0x17ff_ffff, // b .-4
];

#[test]
fn primary_receives_tree_and_secondaries_wait_on_separate_spin_table_entries() {
    let mut m = board(PROBE, true);
    for core in 0..4 {
        write(&m, LOCAL + 0x40 + 4 * core, 0x82); // CNTPNS IRQ, CNTV FIQ
    }
    run(&mut m);
    let dtb = read64(&m, 0x2000);
    assert_eq!(dtb, 447 << 20);
    assert_eq!(read(&m, dtb), 0xedfe_0dd0);
    for core in [0, 3, 1, 2] {
        let record = 0x2000 + core * 64;
        let irq = LOCAL + 0x60 + core * 4;
        if core > 0 {
            assert_eq!(read64(&m, record + 32), 0);
            assert_eq!(read(&m, irq), 0);
            release(&m, core);
            run(&mut m);
            assert_eq!(read64(&m, record), 0);
        }
        for offset in [8, 16, 24] {
            assert_eq!(read64(&m, record + offset), 0);
        }
        assert_eq!(read64(&m, record + 32), 0x8000_0000 + core);
        assert_eq!(read64(&m, record + 40), 4);
        assert_eq!(read64(&m, record + 48), 19_200_000);
        assert_eq!((read64(&m, record + 56) >> 4) & 0xfff, 0xd03);
        assert_eq!(read(&m, irq), 1 << 1);
        assert_eq!(read(&m, irq + 0x10), 1 << 3);
    }
    m.reset(rsemu_core::device::ResetKind::Warm);
    for core in 1..4 {
        assert_eq!(read64(&m, 0xd8 + core * 8), 0);
    }
}

#[test]
fn mailbox_irq_and_fiq_reach_el1_vectors_and_clear_on_return() {
    let mut m = board(
        &[
            0xd2a0_0020, // mov x0,#0x10000
            0xd518_c000, // msr vbar_el1,x0
            0xd500_41bf, // msr spsel,#1
            0xd2a8_0001, // mov x1,#0x40000000
            0xd286_0002, // mov x2,#0x3000
            0xd503_43ff, // msr daifclr,#3
            0xd503_3fdf, // isb
            0xd503_207f, // wfi
            0x17ff_ffff, // b .-4
        ],
        false,
    );
    for (at, words) in [
        (
            0x1_0280,
            [
                0xb940_6023, // ldr w3,[x1,#0x60]  IRQ source
                0xb900_0043, // str w3,[x2]
                0x5280_0203, // mov w3,#0x10
                0xb900_c023, // str w3,[x1,#0xc0]  clear mailbox 0
                0xd69f_03e0, // eret
            ],
        ),
        (
            0x1_0300,
            [
                0xb940_7023, // ldr w3,[x1,#0x70]  FIQ source
                0xb900_0443, // str w3,[x2,#4]
                0x5280_0403, // mov w3,#0x20
                0xb900_c423, // str w3,[x1,#0xc4]  clear mailbox 1
                0xd69f_03e0, // eret
            ],
        ),
    ] {
        for (i, word) in words.into_iter().enumerate() {
            write(&m, at + 4 * i as u64, word);
        }
    }
    write(&m, LOCAL + 0x50, 0x21);
    run(&mut m);
    write(&m, LOCAL + 0x80, 0x10);
    run(&mut m);
    assert_eq!(read(&m, 0x3000), 1 << 4);
    assert_eq!(read(&m, LOCAL + 0xc0), 0);
    write(&m, LOCAL + 0x84, 0x20);
    run(&mut m);
    assert_eq!(read(&m, 0x3004), 1 << 5);
    assert_eq!(read(&m, LOCAL + 0xc4), 0);
}

#[test]
fn relocated_dma_reaches_gpio_and_legacy_irq_routes_to_core_two() {
    let mut m = board(PROBE, false);
    let mem = m.space("mem").unwrap();
    assert!(mem.read(0x2020_0000, Width::U32, MemAttrs::DEBUG).is_err());
    assert!(mem.read(0x2000_3004, Width::U32, MemAttrs::DEBUG).is_err());
    // The DMA sees GPIO at the familiar VC bus address. Feed channel 0 a
    // single-word transfer, interrupting on completion.
    let intc = 0x3f00_b200;
    let dma = 0x3f00_7000;
    write(&m, LOCAL + 0x0c, 2);
    write(&m, intc + 0x10, 1 << 16);
    write(&m, 0x1100, 0x200);
    for (i, value) in [1, 0xc000_1100, 0x7e20_0000, 4, 0, 0]
        .into_iter()
        .enumerate()
    {
        write(&m, 0x1000 + 4 * i as u64, value);
    }
    write(&m, dma + 4, 0xc000_1000);
    write(&m, dma, 1);
    run(&mut m);
    assert_eq!(read64(&m, 0x2000), 0, "no DTB or ATAGs");
    assert_eq!(read64(&m, 0x2020), 0x8000_0000);
    assert_eq!(read(&m, 0x3f20_0000), 0x200);
    assert_eq!(read(&m, intc + 4), 1 << 16);
    assert_eq!(read(&m, LOCAL + 0x60), 0);
    assert_eq!(read(&m, LOCAL + 0x68), 1 << 8);
    write(&m, dma, 1 << 2);
    assert_eq!(read(&m, LOCAL + 0x68), 0);

    // The shared 38.4 MHz timer can wake a different core on its own.
    write(&m, LOCAL + 0x24, 3);
    write(&m, LOCAL + 0x34, 0x3000_0060);
    run(&mut m);
    assert_eq!(read(&m, LOCAL + 0x6c), 1 << 11);
    write(&m, LOCAL + 0x38, 1 << 31);
    assert_eq!(read(&m, LOCAL + 0x6c), 0);
}

#[test]
fn renamed_arm_zimage_is_rejected_at_machine_build() {
    let mut code = [0u32; 12];
    code[9] = 0x016f_2818;
    let Err(err) = build(&code, false) else {
        panic!("the AArch64 core must not be started on a 32-bit zImage")
    };
    let message = err.to_string();
    assert!(
        message.contains("32-bit ARM zImage") && message.contains("AArch64-only"),
        "{message}"
    );
}
