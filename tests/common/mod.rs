//! What the integration tests share: the catalog they build the Raspberry Pi
//! Zero from, under the names the rsemu umbrella crate gives it.
//!
//! These files came from rsemu's `tests/`, where `rsemu::machine::catalog`
//! composed every family in the build. Here the catalog is the families the
//! `raspi0` board names: this crate, the ARM core, the PL011 from the
//! platform family, the bus fabrics, the SD card, the DWC2 and the camera
//! (dev-dependencies at the versions the crate itself asks for). `machine`
//! below is rsemu-core's module with that catalog added, so a moved file
//! changes its `rsemu::` prefix and nothing else.

// Every test binary includes this module and each uses a different part.
#![allow(dead_code, unused_imports, unreachable_pub)]

/// rsemu-core's `machine` module, plus [`catalog`](machine::catalog).
pub mod machine {
    pub use rsemu_core::machine::*;

    /// The composed catalog: the free functions rsemu's
    /// `machine::catalog` has, over the families this crate's tests need.
    pub mod catalog {
        use rsemu_core::Registry;
        use rsemu_core::Result;
        use rsemu_core::machine::{
            Bindings, BuildOptions, Catalog, CatalogEntry, ClassTable, Includes,
        };

        /// Every family a raspi0 board names.
        ///
        /// # Errors
        ///
        /// If two families claim the same class.
        pub fn compose() -> Result<Catalog> {
            let mut c = Catalog::new();
            rsemu_cpu_arm::register(&mut c)?;
            rsemu_bus::register(&mut c)?;
            rsemu_dev_platform::register(&mut c)?;
            rsemu_dev_storage::register(&mut c)?;
            rsemu_dev_usb::register(&mut c)?;
            rsemu_dev_periph::register(&mut c)?;
            #[cfg(feature = "rsemu-dev-display")]
            rsemu_dev_display::register(&mut c)?;
            rsemu_dev_bcm2835::register(&mut c)?;
            Ok(c)
        }

        fn composed() -> Catalog {
            compose().expect("this build's families compose")
        }

        /// The device classes the families register.
        pub fn registry() -> Result<Registry> {
            Ok(compose()?.registry().clone())
        }

        /// The families' bindings.
        pub fn bindings() -> Result<Bindings> {
            Ok(compose()?.bindings().clone())
        }

        /// The validator's class table.
        pub fn classes() -> ClassTable {
            composed().classes().clone()
        }

        /// Every description the families ship, as an `include` table.
        pub fn includes() -> Includes {
            composed().includes()
        }

        /// Build options wired to the families' classes, bindings, shipped
        /// descriptions and snapshot migrations.
        pub fn build_options() -> Result<BuildOptions> {
            Ok(compose()?.build_options())
        }

        /// Every board the families ship.
        pub fn machines() -> Vec<&'static CatalogEntry> {
            composed().machines().to_vec()
        }

        /// One shipped board by name, with or without its `.machine` suffix.
        pub fn machine(name: &str) -> Option<&'static CatalogEntry> {
            compose().ok()?.machine(name)
        }
    }
}

/// rsemu-core's `host` seams, plus the panel scanout and the PNG writer under their old names.
pub mod host {
    pub use rsemu_core::host::*;

    /// rsemu-core's display seam, plus the adapters rsemu re-exported here.
    pub mod display {
        pub use rsemu_core::host::display::*;
        pub use rsemu_host::display::png;

        /// The device-owned framebuffer adapter, from the display family.
        pub mod panel {
            pub use rsemu_dev_display::lcd::panel_display::{PanelScanout, capture};
        }
    }
}
