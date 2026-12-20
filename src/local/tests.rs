use super::*;
use alloc::vec::Vec;
use rsemu_core::state::{MachineShape, Migrations, StateReader, StateWriter};
use rsemu_core::wire::WireIdAllocator;

fn local() -> Local {
    Local::new(&Props::new()).unwrap()
}

fn write(device: &Local, offset: u64, value: u32) {
    device
        .shared
        .write(offset, &value.to_le_bytes(), MemAttrs::DEFAULT)
        .unwrap();
}

fn read(device: &Local, offset: u64) -> u32 {
    let mut bytes = [0; 4];
    device
        .shared
        .read(offset, &mut bytes, MemAttrs::DEFAULT)
        .unwrap();
    u32::from_le_bytes(bytes)
}

#[test]
fn gpu_routes_independently_and_timers_prioritize_fiq() {
    let d = local();
    let ids = WireIdAllocator::new();
    for port in ["gpu-irq", "gpu-fiq", "cntp2", "cntv2"] {
        let pin = d.sink(port, &[]).unwrap();
        pin.sink.set_level(ids.alloc(), pin.line, Level::High);
    }
    assert_eq!(read(&d, 0x60), 1 << 8);
    assert_eq!(read(&d, 0x70), 1 << 8);
    assert_eq!(read(&d, 0x68), 0);
    write(&d, 0x0c, 2 | (3 << 2));
    write(&d, 0x48, 0x2a);
    assert_eq!(read(&d, 0x60), 0);
    assert_eq!(read(&d, 0x70), 0);
    assert_eq!(read(&d, 0x68), (1 << 8) | (1 << 3));
    assert_eq!(read(&d, 0x78), 1 << 1);
    assert_eq!(read(&d, 0x7c), 1 << 8);
}

#[test]
fn mailbox_bits_latch_and_clear_individually() {
    let d = local();
    write(&d, 0xbc, 3);
    write(&d, 0xbc, 5);
    assert_eq!(read(&d, 0xfc), 7);
    assert_eq!(read(&d, 0x6c), 0);
    write(&d, 0x5c, 0x88);
    assert_eq!(read(&d, 0x6c), 0);
    assert_eq!(read(&d, 0x7c), 1 << 7);
    write(&d, 0xfc, 6);
    assert_eq!(read(&d, 0xfc), 1);
    write(&d, 0x5c, 8);
    assert_eq!(read(&d, 0x6c), 1 << 7);
    assert_eq!(read(&d, 0x7c), 0);
    write(&d, 0xfc, 1);
    assert_eq!(read(&d, 0x6c), 0);
}

#[test]
fn local_timer_preserves_phase_and_latches_while_masked() {
    let d = local();
    write(&d, 0x24, 5); // FIQ, core 1
    write(&d, 0x34, ENABLE | 10);
    d.advance_to(26);
    assert_eq!(read(&d, 0x34), ENABLE | PENDING | 10);
    assert_eq!(read(&d, 0x74), 0);
    write(&d, 0x34, ENABLE | INT_ENABLE | 10);
    assert_eq!(read(&d, 0x74), 1 << 11);
    write(&d, 0x38, PENDING);
    assert_eq!(d.next_event_tick(), Some(30));
    d.advance_to(30);
    assert_eq!(d.next_event_tick(), None);
    assert_eq!(read(&d, 0x74), 1 << 11);
    d.advance_to(33);
    write(&d, 0x38, FORCE_RELOAD | PENDING);
    assert_eq!(d.next_event_tick(), Some(43));
    write(&d, 0x34, 0);
    assert_eq!(d.next_event_tick(), None);
    write(&d, 0x34, ENABLE | INT_ENABLE);
    assert_eq!(d.next_event_tick(), Some(33 + (1 << 28)));
}

fn save(d: &Local) -> Vec<u8> {
    let mut shape = MachineShape::new();
    shape.add_device("local", CLASS_NAME).unwrap();
    let mut state = StateWriter::new(shape);
    d.save(&mut state.chunk("local", CLASS_NAME, CLASS.version).unwrap())
        .unwrap();
    state.to_vec().unwrap()
}

#[test]
fn snapshot_restores_pending_mail_and_timer_with_counter_latches() {
    let d = local();
    write(&d, 0x34, ENABLE | INT_ENABLE | 20);
    write(&d, 0x54, 1);
    write(&d, 0x90, 0x35);
    write(&d, 0x1c, u32::MAX);
    write(&d, 0x20, 2);
    assert_eq!(read(&d, 0x1c), u32::MAX);
    d.advance_to(4);
    d.shared.read(0x1c, &mut [0; 4], MemAttrs::DEBUG).unwrap();
    assert!(d.shared.write(0x20, &[0; 4], MemAttrs::DEBUG).is_err());
    write(&d, 0x1c, 10);
    let bytes = save(&d);
    let other = local();
    let state = StateReader::new(&bytes).unwrap();
    let chunk = state
        .load("local", CLASS_NAME, CLASS.version, &Migrations::new())
        .unwrap();
    other.load(&mut chunk.reader()).unwrap();
    assert_eq!(bytes, save(&other));
    assert_eq!(other.next_event_tick(), Some(20));
    assert_eq!(read(&other, 0x64), 1 << 4);
    assert_eq!(read(&other, 0x20), 2);
    assert_eq!(read(&other, 0x1c), 1);
    assert_eq!(read(&other, 0x20), 3);
    write(&other, 0x20, 5);
    assert_eq!(read(&other, 0x1c), 10);
    assert_eq!(read(&other, 0x20), 5);
}
