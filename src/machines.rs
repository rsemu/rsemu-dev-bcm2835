//! The boards the `dev-bcm2835` family ships (`docs/split/design.md` §5, A5):
//! their descriptions, compiled in, and what registering them adds to a
//! [`Catalog`] — each board under its own
//! `machine-*` feature, with the families its description names.

// Every board is optional; a build with none still compiles this module.
#[allow(unused_imports)]
use rsemu_core::machine::{BuiltinImage, Catalog, CatalogEntry};

/// A Raspberry Pi Zero: a Broadcom BCM2835 with its ARM1176JZF-S and 512 MiB,
/// the board SeedSigner runs on. The SD card (`--drive sd=...`) boots as the
/// Pi's firmware would boot it — config.txt, the kernel and the device tree
/// off its FAT partition — and the `kernel` slot takes a bare-metal
/// `kernel.img` instead.
#[cfg(feature = "machine-raspi0")]
#[cfg_attr(docsrs, doc(cfg(feature = "machine-raspi0")))]
pub static RASPI0: CatalogEntry = CatalogEntry {
    name: "raspi0",
    summary: "Raspberry Pi Zero: BCM2835, ARM1176JZF-S, booting Linux off an SD card's FAT partition",
    media: &["kernel"],
    source: include_str!("../machines/raspi0.machine"),
};

/// A Raspberry Pi Zero 2 W with four Cortex-A53s and 512 MiB. Boots an
/// uncompressed AArch64 kernel at EL1 from the card or the `kernel` slot.
#[cfg(feature = "machine-raspi02w")]
#[cfg_attr(docsrs, doc(cfg(feature = "machine-raspi02w")))]
pub static RASPI02W: CatalogEntry = CatalogEntry {
    name: "raspi02w",
    summary: "Raspberry Pi Zero 2 W, four Cortex-A53s, AArch64 kernel8.img on SD or in the kernel slot",
    media: &["kernel", "dtb", "cmdline", "config"],
    source: include_str!("../machines/raspi02w.machine"),
};

/// A Raspberry Pi Zero 2 W with four Cortex-A53s running the AArch32
/// subset. The local mailbox releases the three secondary cores.
#[cfg(feature = "machine-raspi02w-arm32")]
#[cfg_attr(docsrs, doc(cfg(feature = "machine-raspi02w-arm32")))]
pub static RASPI02W_ARM32: CatalogEntry = CatalogEntry {
    name: "raspi02w-arm32",
    summary: "Raspberry Pi Zero 2 W, four Cortex-A53s, 32-bit kernel7.img on SD or in the kernel slot",
    media: &["kernel", "dtb", "cmdline", "config"],
    source: include_str!("../machines/raspi02w-arm32.machine"),
};

/// A SeedSigner: the [`RASPI0`] board with the Waveshare 1.3″ LCD HAT on its
/// header — the ST7789 panel on SPI0 as the display, the joystick and three
/// keys on GPIO. Its description `include`s raspi0's and `extends` it.
#[cfg(feature = "machine-seedsigner")]
#[cfg_attr(docsrs, doc(cfg(feature = "machine-seedsigner")))]
pub static SEEDSIGNER: CatalogEntry = CatalogEntry {
    name: "seedsigner",
    summary: "SeedSigner: a Raspberry Pi Zero with the Waveshare 1.3\" ST7789 joystick HAT",
    media: &["kernel"],
    source: include_str!("../machines/seedsigner.machine"),
};

/// The Zero 2 W in AArch32 with the same Waveshare 1.3″ LCD HAT as the
/// original SeedSigner board. The 32-bit boot media slots are inherited.
#[cfg(feature = "machine-seedsigner-pi02w")]
#[cfg_attr(docsrs, doc(cfg(feature = "machine-seedsigner-pi02w")))]
pub static SEEDSIGNER_PI02W: CatalogEntry = CatalogEntry {
    name: "seedsigner-pi02w",
    summary: "Raspberry Pi Zero 2 W in AArch32 with the Waveshare 1.3″ ST7789 joystick HAT",
    media: &["kernel", "dtb", "cmdline", "config"],
    source: include_str!("../machines/seedsigner-pi02w.machine"),
};

/// Add this family's boards, chip templates and built-in images to `c`, and
/// register the families the boards' descriptions name.
///
/// # Errors
///
/// If a board or template of the same name and different text is already in
/// the catalog, or registering a family fails.
#[allow(unused_variables)]
pub(crate) fn register(c: &mut Catalog) -> rsemu_core::Result<()> {
    #[cfg(feature = "machine-raspi0")]
    {
        rsemu_cpu_arm::register(c)?;
        rsemu_dev_platform::register(c)?;
        rsemu_dev_storage::register(c)?;
        rsemu_dev_usb::register(c)?;
        c.add_machine(&RASPI0)?;
    }
    #[cfg(any(feature = "machine-raspi02w", feature = "machine-raspi02w-arm32"))]
    {
        rsemu_cpu_arm::register(c)?;
        rsemu_dev_platform::register(c)?;
        rsemu_dev_storage::register(c)?;
        rsemu_dev_periph::register(c)?;
        rsemu_dev_usb::register(c)?;
        #[cfg(feature = "machine-raspi02w")]
        c.add_machine(&RASPI02W)?;
        #[cfg(all(feature = "machine-raspi02w-arm32", not(feature = "machine-raspi02w")))]
        c.add_template("raspi02w", include_str!("../machines/raspi02w.machine"))?;
        #[cfg(feature = "machine-raspi02w-arm32")]
        c.add_machine(&RASPI02W_ARM32)?;
    }
    #[cfg(feature = "machine-seedsigner")]
    {
        rsemu_cpu_arm::register(c)?;
        rsemu_dev_display::register(c)?;
        rsemu_dev_periph::register(c)?;
        rsemu_dev_platform::register(c)?;
        rsemu_dev_storage::register(c)?;
        rsemu_dev_usb::register(c)?;
        c.add_machine(&SEEDSIGNER)?;
    }
    #[cfg(feature = "machine-seedsigner-pi02w")]
    {
        rsemu_dev_display::register(c)?;
        c.add_machine(&SEEDSIGNER_PI02W)?;
    }
    Ok(())
}
