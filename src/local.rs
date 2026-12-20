//! BCM2836/2837 ARM-local interrupts at 0x4000_0000.
//!
//! Broadcom, *Quad-A7 control*, rev 3.4, §§4.2–4.11 (Raspberry Pi's
//! bcm2836-peripherals.pdf). Each core has four timer inputs and four
//! mailboxes. FIQ takes precedence over IRQ for the same source. The GPU
//! IRQ and FIQ from the legacy interrupt controller route independently.
//!
//! The board clocks this block at both edges of the 19.2 MHz crystal. The
//! shared counter reads at the crystal rate, matching the four CPU timers.
//! The CPU model fixes that rate at construction. Control, prescaler and
//! counter writes are local to this block and cannot retime the CPUs.
//! No secure or hypervisor timer, PMU or AXI performance inputs are wired.

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::sync::Arc;
use core::fmt;

use rsemu_core::device::{Device, DeviceClass, RealizeCtx, ResetKind, SinkPin};
use rsemu_core::error::{BusError, Error, Result};
use rsemu_core::machine::realize::Instance;
use rsemu_core::machine::validate::{ClassSchema, PortDir, port_index};
use rsemu_core::props::Props;
use rsemu_core::sched::{AccessKind, LazyHandle};
use rsemu_core::space::{AccessConstraints, MemAttrs, MemOps, MemResult, Region, RegionRef};
use rsemu_core::state::{ChunkReader, ChunkWriter, Sink, Source};
use rsemu_core::sync::{AtomicU64, LockRank, Mutex, Ordering};
use rsemu_core::value::{Endian, Width};
use rsemu_core::wire::{Level, WireId, WireSink, WireSource};

/// Machine class for the four-core interrupt router.
pub const CLASS_NAME: &str = "bcm2836.local";

const GPU_IRQ: u32 = 8;
const GPU_FIQ: u32 = 9;
const RELOAD: u32 = (1 << 28) - 1;
const ENABLE: u32 = 1 << 28;
const INT_ENABLE: u32 = 1 << 29;
const FORCE_RELOAD: u32 = 1 << 30;
const PENDING: u32 = 1 << 31;

#[derive(Debug, Default, Clone, Copy)]
struct State {
    // Inputs 0..3 are CNTPNS, 4..7 CNTV, 8..9 GPU IRQ and FIQ.
    inputs: u32,
    gpu_route: u8,
    pmu_route: u8,
    timer_ctrl: [u8; 4],
    mailbox_ctrl: [u8; 4],
    mailboxes: [u32; 16],
    control: u32,
    prescaler: u32,
    counter_offset: u64,
    read_high: u32,
    write_low: u32,
    local_route: u8,
    local_ctrl: u32,
    remaining: u32,
    tick: u64,
}

impl State {
    fn sources(&self, core: usize, fiq: bool) -> u32 {
        let select = |control: u8| {
            u32::from(if fiq {
                control >> 4
            } else {
                control & !(control >> 4)
            }) & 15
        };
        let mut local = ((self.inputs >> core) & 1) << 1;
        local |= ((self.inputs >> (4 + core)) & 1) << 3;
        local &= select(self.timer_ctrl[core]);
        let mail = select(self.mailbox_ctrl[core]);
        for i in 0..4 {
            if self.mailboxes[core * 4 + i] != 0 {
                local |= (mail & (1 << i)) << 4;
            }
        }
        let (input, dest) = if fiq {
            (GPU_FIQ, self.gpu_route >> 2)
        } else {
            (GPU_IRQ, self.gpu_route & 3)
        };
        if self.inputs & (1 << input) != 0 && usize::from(dest) == core {
            local |= 1 << 8;
        }
        if usize::from(self.local_route) == core + 4 * usize::from(fiq)
            && self.local_ctrl & (INT_ENABLE | PENDING) == INT_ENABLE | PENDING
        {
            local |= 1 << 11;
        }
        local
    }

    fn read(&mut self, offset: u64, debug: bool) -> u32 {
        let core = (offset as usize >> 2) & 3;
        match offset {
            0x00 => self.control,
            0x08 => self.prescaler,
            0x0c => self.gpu_route.into(),
            0x10 | 0x14 => self.pmu_route.into(),
            0x1c => {
                let count = (self.tick / 2).wrapping_add(self.counter_offset);
                if !debug {
                    self.read_high = (count >> 32) as u32;
                }
                count as u32
            }
            0x20 => self.read_high,
            0x24 => self.local_route.into(),
            0x34 => self.local_ctrl,
            0x40..=0x4c => self.timer_ctrl[core].into(),
            0x50..=0x5c => self.mailbox_ctrl[core].into(),
            0x60..=0x6c => self.sources(core, false),
            0x70..=0x7c => self.sources(core, true),
            0xc0..=0xfc => self.mailboxes[((offset - 0xc0) / 4) as usize],
            _ => 0,
        }
    }

    fn period(&self) -> u32 {
        // The maximum interval is 2^28 pulses (§4.11). A zero load
        // lets the 28-bit down-counter wrap for one full interval.
        match self.local_ctrl & RELOAD {
            0 => RELOAD + 1,
            divider => divider,
        }
    }

    fn write(&mut self, offset: u64, value: u32) {
        let core = (offset as usize >> 2) & 3;
        match offset {
            0x00 => self.control = value & 0x300,
            0x08 => self.prescaler = value,
            0x0c => self.gpu_route = value as u8 & 15,
            0x10 => self.pmu_route |= value as u8,
            0x14 => self.pmu_route &= !(value as u8),
            0x1c => self.write_low = value,
            0x20 => {
                let new = u64::from(value) << 32 | u64::from(self.write_low);
                self.counter_offset = new.wrapping_sub(self.tick / 2);
            }
            0x24 => self.local_route = value as u8 & 7,
            0x34 => {
                let running = self.local_ctrl & ENABLE != 0;
                self.local_ctrl =
                    (self.local_ctrl & PENDING) | (value & (RELOAD | ENABLE | INT_ENABLE));
                if !running || value & ENABLE == 0 {
                    self.remaining = self.period();
                }
            }
            0x38 => {
                self.local_ctrl &= !(value & PENDING);
                if value & FORCE_RELOAD != 0 {
                    self.remaining = self.period();
                }
            }
            0x40..=0x4c => self.timer_ctrl[core] = value as u8,
            0x50..=0x5c => self.mailbox_ctrl[core] = value as u8,
            0x80..=0xbc => self.mailboxes[((offset - 0x80) / 4) as usize] |= value,
            0xc0..=0xfc => self.mailboxes[((offset - 0xc0) / 4) as usize] &= !value,
            _ => {}
        }
    }

    fn advance(&mut self, tick: u64) {
        if tick <= self.tick {
            return;
        }
        let elapsed = tick - self.tick;
        self.tick = tick;
        if self.local_ctrl & ENABLE != 0 {
            if elapsed < u64::from(self.remaining) {
                self.remaining -= elapsed as u32;
            } else {
                let over = elapsed - u64::from(self.remaining);
                let period = self.period();
                self.remaining = period - (over % u64::from(period)) as u32;
                self.local_ctrl |= PENDING;
            }
        }
    }
}

/// Output order is IRQ0..3 then FIQ0..3. No wire call holds a lock.
struct Shared {
    state: Mutex<State>,
    outputs: Mutex<[Option<WireSource>; 8]>,
    lazy: Mutex<Option<LazyHandle>>,
    current: AtomicU64,
    next: AtomicU64,
}

impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalRegisters").finish_non_exhaustive()
    }
}

impl Shared {
    fn refresh(&self) {
        let s = *self.state.lock();
        self.current.store(s.tick, Ordering::Relaxed);
        let next = if s.local_ctrl & (ENABLE | INT_ENABLE | PENDING) == ENABLE | INT_ENABLE {
            s.tick.saturating_add(u64::from(s.remaining))
        } else {
            u64::MAX
        };
        self.next.store(next, Ordering::Relaxed);
        let pins = self.outputs.lock().clone();
        for (index, output) in pins.iter().enumerate() {
            if let Some(pin) = output {
                pin.set(Level::from_bool(s.sources(index % 4, index >= 4) != 0));
            }
        }
    }

    fn sync(&self, attrs: MemAttrs) {
        let handle = self.lazy.lock().clone();
        if let Some(handle) = handle {
            let _ = handle.sync(if attrs.debug {
                AccessKind::Debug
            } else {
                AccessKind::Guest
            });
        }
    }
}

impl WireSink for Shared {
    fn set_level(&self, _source: WireId, line: u32, level: Level) {
        let mask = 1 << line;
        {
            let mut s = self.state.lock();
            if level.is_high() {
                s.inputs |= mask;
            } else {
                s.inputs &= !mask;
            }
        }
        self.refresh();
    }
}

impl MemOps for Shared {
    fn read(&self, offset: u64, dst: &mut [u8], attrs: MemAttrs) -> MemResult {
        if dst.len() != 4 {
            return Err(BusError::BadAccess);
        }
        self.sync(attrs);
        let value = self.state.lock().read(offset, attrs.debug);
        dst.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    fn write(&self, offset: u64, src: &[u8], attrs: MemAttrs) -> MemResult {
        if attrs.debug {
            return Err(BusError::BadAccess);
        }
        let value = u32::from_le_bytes(src.try_into().map_err(|_| BusError::BadAccess)?);
        self.sync(attrs);
        self.state.lock().write(offset, value);
        self.refresh();
        if matches!(offset, 0x34 | 0x38) {
            let handle = self.lazy.lock().clone();
            if let Some(handle) = handle {
                handle.event_moved();
            }
        }
        Ok(())
    }

    fn constraints(&self) -> AccessConstraints {
        AccessConstraints::word(Width::U32, Endian::Little)
    }
}

/// BCM2836 local peripheral block, shared by all four CPUs.
#[derive(Debug)]
pub struct Local {
    shared: Arc<Shared>,
    region: RegionRef,
}

impl Local {
    fn new(props: &Props) -> Result<Self> {
        props.reader().finish()?;
        let shared = Arc::new(Shared {
            state: Mutex::with_rank(LockRank::DEVICE, State::default()),
            outputs: Mutex::with_rank(LockRank::LEAF, Default::default()),
            lazy: Mutex::with_rank(LockRank::LEAF, None),
            current: AtomicU64::new(0),
            next: AtomicU64::new(u64::MAX),
        });
        let region = Arc::new(Region::io(CLASS_NAME, 0x100, shared.clone()));
        Ok(Self { shared, region })
    }
}

/// The local interrupt controller, mailboxes and timer.
pub static CLASS: DeviceClass = DeviceClass {
    name: CLASS_NAME,
    version: 1,
    summary: "BCM2836 quad-core local interrupts, mailboxes and timer",
    properties: &[],
    construct: |props| Ok(Box::new(Local::new(props)?)),
};

impl Device for Local {
    fn class(&self) -> &'static DeviceClass {
        &CLASS
    }
    fn realize(&self, _ctx: &mut RealizeCtx<'_>) -> Result<()> {
        Ok(())
    }

    fn region(&self, name: &str) -> Option<RegionRef> {
        matches!(name, "" | "regs").then(|| Arc::clone(&self.region))
    }

    fn reset(&self, _kind: ResetKind) {
        {
            let mut s = self.shared.state.lock();
            *s = State {
                tick: s.tick,
                inputs: s.inputs,
                ..State::default()
            };
        }
        self.shared.refresh();
    }

    fn sink(&self, port: &str, _sources: &[WireId]) -> Option<SinkPin> {
        let line = match port {
            "gpu-irq" => GPU_IRQ,
            "gpu-fiq" => GPU_FIQ,
            _ => port_index(port, "cntp", 4)
                .or_else(|| port_index(port, "cntv", 4).map(|i| i + 4))?,
        };
        Some(SinkPin {
            sink: self.shared.clone(),
            line,
        })
    }

    fn connect(&self, port: &str, source: WireSource) -> Result<()> {
        let line = port_index(port, "irq", 4)
            .or_else(|| port_index(port, "fiq", 4).map(|i| i + 4))
            .ok_or_else(|| Error::Config {
                at: port.to_string(),
                message: "expected irq0..irq3 or fiq0..fiq3".to_string(),
            })?;
        self.shared.outputs.lock()[line as usize] = Some(source);
        Ok(())
    }
    fn announce(&self, _port: &str) {
        self.shared.refresh();
    }

    fn save(&self, w: &mut ChunkWriter<'_>) -> Result<()> {
        let s = *self.shared.state.lock();
        w.write_u32(s.inputs)?;
        w.write_u8(s.gpu_route)?;
        w.write_u8(s.pmu_route)?;
        for value in s.timer_ctrl.into_iter().chain(s.mailbox_ctrl) {
            w.write_u8(value)?;
        }
        for value in s.mailboxes {
            w.write_u32(value)?;
        }
        w.write_u32(s.control)?;
        w.write_u32(s.prescaler)?;
        w.write_u64(s.counter_offset)?;
        w.write_u32(s.read_high)?;
        w.write_u32(s.write_low)?;
        w.write_u8(s.local_route)?;
        w.write_u32(s.local_ctrl)?;
        w.write_u32(s.remaining)?;
        w.write_u64(s.tick)
    }

    fn load(&self, r: &mut ChunkReader<'_>) -> Result<()> {
        let mut s = State {
            inputs: r.read_u32()? & 0x3ff,
            gpu_route: r.read_u8()? & 15,
            pmu_route: r.read_u8()?,
            ..State::default()
        };
        for value in s.timer_ctrl.iter_mut().chain(&mut s.mailbox_ctrl) {
            *value = r.read_u8()?;
        }
        for value in &mut s.mailboxes {
            *value = r.read_u32()?;
        }
        s.control = r.read_u32()? & 0x300;
        s.prescaler = r.read_u32()?;
        s.counter_offset = r.read_u64()?;
        s.read_high = r.read_u32()?;
        s.write_low = r.read_u32()?;
        s.local_route = r.read_u8()? & 7;
        s.local_ctrl = r.read_u32()? & !FORCE_RELOAD;
        s.remaining = r.read_u32()?.min(RELOAD + 1);
        if s.local_ctrl & ENABLE != 0 {
            s.remaining = s.remaining.max(1);
        }
        s.tick = r.read_u64()?;
        *self.shared.state.lock() = s;
        self.shared.refresh();
        Ok(())
    }

    fn is_lazy(&self) -> bool {
        true
    }
    fn current_tick(&self) -> u64 {
        self.shared.current.load(Ordering::Relaxed)
    }
    fn advance_to(&self, target: u64) {
        self.shared.state.lock().advance(target);
        self.shared.refresh();
    }
    fn next_event_tick(&self) -> Option<u64> {
        let next = self.shared.next.load(Ordering::Relaxed);
        (next != u64::MAX).then_some(next)
    }
    fn attach_lazy(&self, handle: LazyHandle) {
        *self.shared.lazy.lock() = Some(handle);
    }
}

impl Instance for Local {}

pub(crate) fn register(registry: &mut rsemu_core::Registry) -> Result<()> {
    registry.add(&CLASS)
}

pub(crate) fn bind(bindings: &mut rsemu_core::machine::Bindings) -> Result<()> {
    bindings.bind(CLASS_NAME, |props| Ok(Arc::new(Local::new(props)?)))
}

pub(crate) fn schema() -> ClassSchema {
    ClassSchema::new(CLASS_NAME)
        .region("")
        .region("regs")
        .port("gpu-irq", PortDir::In)
        .port("gpu-fiq", PortDir::In)
        .port_bank("cntp", PortDir::In, 4)
        .port_bank("cntv", PortDir::In, 4)
        .port_bank("irq", PortDir::Out, 4)
        .port_bank("fiq", PortDir::Out, 4)
}

#[cfg(test)]
mod tests;
