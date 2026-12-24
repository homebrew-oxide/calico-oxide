// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Connects to access points with the wireless hardware of the DSi.
//!
//! It supports open networks, WEP and WPA2 with AES.

use crate::{dsi_only::twlwifi as imp, netbuf::NetBuf, ntrwifi::BssTable, thread::SpawnError};
use calico_dev::{tmio, wlan::*};

pub use calico_dev::ar6k::{Error as ChipError, TX_HEADROOM};

/// Receives the table and the number of networks.
#[doc(alias = "TwlWifiScanCompleteFn")]
pub type ScanCallback = fn(BssTable, usize);

/// Receives whether the console joined the network. This also reports the end of a connection.
/// Then, the number is a reason code of 802.11.
#[doc(alias = "TwlWifiAssocFn")]
pub type AssocCallback = fn(bool, u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The program has no access to the hardware, or it is already in use.
    Unavailable,
    /// The chip does not answer like an SDIO card.
    Card(tmio::Error),
    Chip(ChipError),
    Thread(SpawnError),
    /// A scan is still running.
    Scanning,
    /// There is no channel to scan, or the SSID is too long.
    InvalidFilter,
    /// The network needs a key.
    MissingKey,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("the wireless hardware is not available"),
            Self::Card(error) => core::fmt::Display::fmt(error, f),
            Self::Chip(error) => core::fmt::Display::fmt(error, f),
            Self::Thread(error) => core::fmt::Display::fmt(error, f),
            Self::Scanning => f.write_str("a scan is still running"),
            Self::InvalidFilter => f.write_str("no channel to scan, or the SSID is too long"),
            Self::MissingKey => f.write_str("the network needs a key"),
        }
    }
}

impl core::error::Error for Error {}

impl From<ChipError> for Error {
    fn from(error: ChipError) -> Self {
        Self::Chip(error)
    }
}

dsi_gates! {
    /// Turns the hardware on. `receive` gets all Ethernet frames, in the thread of the driver.
    ///
    /// The system has to load the firmware of the chip before it starts the program.
    #[doc(alias = "twlwifiInit")]
    pub fn init(receive: fn(NetBuf)) -> Result<(), Error> {
        imp::init(receive)
    } else { Err(Error::Unavailable) }

    /// Leaves the network and stops the driver.
    #[doc(alias = "twlwifiExit")]
    pub fn exit() {
        imp::exit()
    } else {}

    #[doc(alias = "twlwifiIsScanning")]
    pub fn is_scanning() -> bool {
        imp::is_scanning()
    } else { false }

    #[doc(alias = "twlwifiStartScan")]
    pub fn start_scan(
        table: BssTable,
        filter: &WlanBssScanFilter,
        callback: ScanCallback,
    ) -> Result<(), Error> {
        imp::start_scan(table, filter, callback)
    } else { Err(Error::Unavailable) }

    /// Connects to a network. The result comes to the callback. Only open networks need no key.
    #[doc(alias = "twlwifiAssociate")]
    pub fn associate(
        bss: &WlanBssDesc,
        auth: Option<&WlanAuthData>,
        callback: AssocCallback,
    ) -> Result<(), Error> {
        imp::associate(bss, auth, callback)
    } else { Err(Error::Unavailable) }

    /// Leaves the network. The callback of [`associate`] reports the end.
    #[doc(alias = "twlwifiDisassociate")]
    pub fn disassociate() -> Result<(), Error> {
        imp::disassociate()
    } else { Err(Error::Unavailable) }

    /// Sends an Ethernet frame. It needs [`TX_HEADROOM`].
    #[doc(alias = "twlwifiTx")]
    pub fn tx(packet: NetBuf) -> Result<(), Error> {
        imp::tx(packet)
    } else { Err(Error::Unavailable) }
}
