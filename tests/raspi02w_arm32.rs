//! Synthetic AArch32 guests on all four Cortex-A53s, with no firmware binaries.
#![cfg(all(feature = "machine-raspi02w-arm32", feature = "std"))]

use rsemu_core::clock::GlobalTime;
use rsemu_core::dt::fdt::FdtWriter;
use rsemu_core::machine::Catalog;
use rsemu_core::machine::Machine;
use rsemu_core::space::MemAttrs;
use rsemu_core::value::Width;

const LOCAL: u64 = 0x4000_0000;

fn board(code: &[u32], dtb: bool) -> Machine {
    build(code, dtb, "interp").unwrap()
}

fn build(code: &[u32], dtb: bool, engine: &str) -> rsemu_core::Result<Machine> {
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog)?;
    let entry = catalog.machine("raspi02w-arm32").unwrap();
    let bytes: Vec<_> = code.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut options = catalog
        .build_options()
        .with_param("engine", engine)
        .with_media("kernel", bytes);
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

fn write(m: &Machine, addr: u64, value: u64) {
    m.space("mem")
        .unwrap()
        .write(addr, Width::U32, value, MemAttrs::DEFAULT)
        .unwrap();
}

// Assembled with llvm-mc -triple=armv8a-none-eabi. Each core saves
// r0-r2, identity and boot mode. Both generic timers wake its masked
// WFI, letting it record the two pending sources before clearing them.
// Core 0 then waits for a core number at 0x3000, sends that core its
// own kernel entry via mailbox 3, and wakes sleeping peers with SEV.
const PROBE: &[u32] = &[
    0xee10_3fb0, // mrc p15,0,r3,c0,c0,5 (MPIDR)
    0xee10_4f10, // mrc p15,0,r4,c0,c0,0 (MIDR)
    0xee1e_5f10, // mrc p15,0,r5,c14,c0,0 (CNTFRQ)
    0xe10f_6000, // mrs r6,cpsr
    0xe203_8003, // and r8,r3,#3
    0xe3a0_7a02, // mov r7,#0x2000
    0xe087_7308, // add r7,r7,r8,lsl #6
    0xe8a7_007f, // stmia r7!,{r0-r6}
    0xe3a0_0014, // mov r0,#20
    0xee0e_0f12, // CNTP_TVAL
    0xee0e_0f13, // CNTV_TVAL
    0xe3a0_0001, // mov r0,#1
    0xee0e_0f32, // CNTP_CTL
    0xee0e_0f33, // CNTV_CTL
    0xe320_f003, // wfi
    0xe3a0_6101, // mov r6,#0x40000000
    0xe086_5108, // add r5,r6,r8,lsl #2
    0xe595_0060, // ldr r0,[r5,#0x60]
    0xe595_1070, // ldr r1,[r5,#0x70]
    0xe8a7_0003, // stmia r7!,{r0,r1}
    0xe3a0_0000, // mov r0,#0
    0xee0e_0f32, // CNTP_CTL
    0xee0e_0f33, // CNTV_CTL
    0xe358_0000, // cmp r8,#0
    0x1aff_fffe, // bne .
    0xe3a0_5a03, // mov r5,#0x3000
    0xe3a0_7902, // mov r7,#0x8000
    0xe595_8000, // wait: ldr r8,[r5]
    0xe358_0000, // cmp r8,#0
    0x0aff_fffc, // beq wait
    0xe086_8208, // add r8,r6,r8,lsl #4
    0xe588_708c, // str r7,[r8,#0x8c]
    0xe585_0000, // str r0,[r5]
    0xf57f_f04f, // dsb sy
    0xe320_f004, // sev
    0xeaff_fff6, // b wait
];

#[test]
fn arm32_handoff_local_timers_and_mailbox_3_start_on_all_four_cores() {
    let mut m = board(PROBE, true);
    for core in 0..4 {
        write(&m, LOCAL + 0x40 + 4 * core, 0x82); // CNTPNS IRQ, CNTV FIQ
    }
    run(&mut m);
    assert_eq!(read(&m, 0x2004), 0xc42);
    assert_eq!(read(&m, 0x2008), 447 << 20);
    assert_eq!(read(&m, 447 << 20), 0xedfe_0dd0);
    for core in [0, 3, 1, 2] {
        let record = 0x2000 + 64 * core;
        if core > 0 {
            assert_eq!(read(&m, record + 12), 0);
            write(&m, 0x3000, core);
            // A sibling may have spent this quantum before CPU0 sends SEV.
            run(&mut m);
            run(&mut m);
            assert_eq!(read(&m, 0x3000), 0);
            assert_eq!(read(&m, LOCAL + 0xcc + core * 16), 0);
        }
        assert_eq!(read(&m, record), 0);
        assert_eq!(read(&m, record + 12), 0x8000_0000 + core);
        assert_eq!(read(&m, record + 16), 0x410f_d034);
        assert_eq!(read(&m, record + 20), 19_200_000);
        assert_eq!(read(&m, record + 24) & 0xff, 0xd3); // masked SVC in ARM state
        assert_eq!(read(&m, record + 28), 2);
        assert_eq!(read(&m, record + 32), 8);
        assert_eq!(read(&m, LOCAL + 0x60 + core * 4), 0);
        assert_eq!(read(&m, LOCAL + 0x70 + core * 4), 0);
    }
}

#[test]
fn arm32_unmasked_physical_timer_enters_irq_and_returns_from_wfi() {
    let mut kernel = vec![
        0xe3a0_4101, // mov r4,#0x40000000
        0xe3a0_5a03, // mov r5,#0x3000
        0xe3a0_0002, // mov r0,#2
        0xe584_0040, // str r0,[r4,#0x40] (CNTPNS IRQ)
        0xe3a0_0014, // mov r0,#20
        0xee0e_0f12, // CNTP_TVAL
        0xe3a0_0001, // mov r0,#1
        0xee0e_0f32, // CNTP_CTL
        0xf108_0080, // cpsie i
        0xe320_f003, // wfi
        0xe3a0_002a, // mov r0,#42
        0xe585_0004, // str r0,[r5,#4]
        0xeaff_fffe, // b .
    ];
    kernel.resize(0x100 / 4, 0);
    kernel.extend([
        0xe594_0060, // ldr r0,[r4,#0x60] (IRQ source)
        0xe585_0000, // str r0,[r5]
        0xe3a0_0000, // mov r0,#0
        0xee0e_0f32, // CNTP_CTL
        0xe25e_f004, // subs pc,lr,#4
    ]);
    let mut m = board(&kernel, false);
    write(&m, 0x18, 0xea00_2038); // b 0x8100
    run(&mut m);
    assert_eq!(read(&m, 0x3000), 2);
    assert_eq!(read(&m, 0x3004), 42);
    assert_eq!(read(&m, LOCAL + 0x60), 0);
}

#[test]
fn pending_physical_timer_survives_restore_before_local_irq_is_routed() {
    // Let the comparator expire while the local input is disabled.
    // WFI cannot wake until we route CNTPNS to the core's IRQ.
    let engine = if cfg!(feature = "cpu-arm-aprofile-lift") {
        "jit-host"
    } else {
        "interp"
    };
    let mut m = build(
        &[
            0xe3a0_5a03, // mov r5,#0x3000
            0xe3a0_0014, // mov r0,#20
            0xee0e_0f12, // CNTP_TVAL
            0xe3a0_0001, // mov r0,#1
            0xee0e_0f32, // CNTP_CTL
            0xe320_f003, // wfi
            0xe3a0_002a, // mov r0,#42
            0xe585_0004, // str r0,[r5,#4]
            0xe3a0_0000, // mov r0,#0
            0xee0e_0f32, // CNTP_CTL
            0xeaff_fffe, // b .
        ],
        false,
        engine,
    )
    .unwrap();
    run(&mut m);
    let saved = m.save().unwrap();
    for restore in [false, true] {
        if restore {
            m.load(&saved).unwrap();
        }
        assert_eq!(read(&m, 0x3004), 0);
        assert_eq!(read(&m, LOCAL + 0x60), 0);
        write(&m, LOCAL + 0x40, 2);
        assert_eq!(read(&m, LOCAL + 0x60), 2);
        run(&mut m);
        assert_eq!(read(&m, 0x3004), 42);
        assert_eq!(read(&m, LOCAL + 0x60), 0);
    }
}

/// The same CPU override works on both the bare board and the HAT.
/// The guest enables CP10/CP11 and FPEXC, doubles 16 bytes in Q0 and
/// stores the result, then copies one lane through R1 into Q2.
/// MVFR1 leaves full NEON unadvertised.
#[cfg(feature = "cpu-arm-aprofile-neon")]
#[test]
fn optional_integer_simd_runs_with_guest_controlled_access() {
    let code: [u32; 15] = [
        0xe3a0_060f, // mov r0,#0xf00000
        0xee01_0f50, // mcr p15,0,r0,c1,c0,2
        0xf57f_f06f, // isb
        0xe3a0_0101, // mov r0,#(1<<30)
        0xeee8_0a10, // vmsr fpexc,r0
        0xe3a0_2a02, // mov r2,#0x2000
        0xf382_0e51, // vmov.i8 q0,#0xa1
        0xf200_0840, // vadd.i8 q0,q0,q0
        0xf402_0a0d, // vst1.8 {d0,d1},[r2]!
        0xeef1_1b70, // vmov.u8 r1,d1[7]
        0xeea4_1b30, // vdup.16 q2,r1
        0xf402_4a4d, // vst1.16 {d4,d5},[r2]!
        0xeef6_0a10, // vmrs r0,mvfr1
        0xe582_0000, // str r0,[r2]
        0xeaff_fffe, // b .
    ];
    let mut catalog = Catalog::new();
    rsemu_dev_bcm2835::register(&mut catalog).unwrap();
    for name in [
        "raspi02w-arm32",
        #[cfg(feature = "machine-seedsigner-pi02w")]
        "seedsigner-pi02w",
    ] {
        let entry = catalog.machine(name).unwrap();
        let options = catalog
            .build_options()
            .with_param("cpu-model", "cortex-a53-a32-simd")
            .with_media(
                "kernel",
                code.into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect::<Vec<_>>(),
            );
        let mut machine =
            rsemu_core::machine::build(entry.name, entry.source, catalog.registry(), &options)
                .unwrap();
        run(&mut machine);
        for offset in [0, 4, 8, 12] {
            assert_eq!(read(&machine, 0x2000 + offset), 0x4242_4242);
        }
        for offset in [0, 4, 8, 12] {
            assert_eq!(read(&machine, 0x2010 + offset), 0x0042_0042);
        }
        assert_eq!(read(&machine, 0x2020), 0x0100_0011);
    }
}
