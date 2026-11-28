//! How the host reaches the engine: its own authenticated channels to the
//! engine's control API on the loopback interface. The engine's token stays
//! in this process; nothing of it goes to a remote device.
use crate::display::engine_rpc::open_controller;
use std::path::PathBuf;
use tokio::sync::mpsc;
use tonic::{
    metadata::{Ascii, MetadataValue},
    transport::Channel,
};

#[derive(Clone)]
pub(crate) enum EngineLink {
    /// The engine that runs the AVD in `avd`, found by its ports.
    Avd {
        console: u16,
        rpc: u16,
        avd: PathBuf,
    },
    /// A channel that is already open (tests).
    #[cfg(test)]
    Direct(Channel),
}

impl EngineLink {
    pub(crate) async fn connect(&self) -> Result<(Channel, MetadataValue<Ascii>), String> {
        match self {
            Self::Avd { console, rpc, avd } => {
                // Held open while the controller is looked for.
                let (_keep, waiting) = mpsc::unbounded_channel::<()>();
                open_controller(*console, *rpc, avd, &waiting)
                    .await
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| "the engine is gone".to_owned())
            }
            #[cfg(test)]
            Self::Direct(channel) => Ok((channel.clone(), "Bearer test".parse().unwrap())),
        }
    }
}
