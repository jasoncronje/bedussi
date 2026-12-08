//! `bedussi-observe`: the phase 1 recorder that runs on the hub while Eight
//! Sleep's software still runs the bed. It only watches: it never sends a
//! command to the bed and never stops, restarts or replaces an Eight Sleep
//! program. Its only network use is one read-only subscription to the NATS
//! server on loopback.
//!
//! - [`record`]: copies raw sensor data from NATS and/or the hub's RAW files
//!   into rotating RAW files, within a disk cap and a free-space floor.
//! - [`strace`]: decodes `capture-frank.sh` logs of `dac.sock` traffic.
//! - [`summary`]: per-type counts, time ranges, gaps and bytes per hour.
//!
//! Nothing here has run on a Pod 4 hub yet.

pub mod cli;
pub mod files;
pub mod limits;
pub mod nats;
pub mod output;
pub mod record;
pub mod state;
pub mod strace;
pub mod summary;
