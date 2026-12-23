// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Commands of the boot loader.

use super::{Device, Error, System, regs};
use crate::{
    sdio::SDIO_BLOCK_SZ,
    wire::{Wire, wire},
};

calico_abi::c_enum! {
    pub enum Ar6kBmiCommand {
        NoCommand = 0,
        Done = 1,
        ReadMemory = 2,
        WriteMemory = 3,
        Execute = 4,
        SetAppStart = 5,
        ReadSocRegister = 6,
        WriteSocRegister = 7,
        GetTargetInfo = 8,
        RomPatchInstall = 9,
        RomPatchUninstall = 10,
        RomPatchActivate = 11,
        RomPatchDeactivate = 12,
        LzStreamStart = 13,
        LzData = 14,
        NvramProcess = 15,
    }
}

wire! {
    pub struct Ar6kBmiTargetInfo = 8 {
        pub target_ver: u32,
        pub target_type: u32,
    }
}

const COMMAND_LEN: usize = 12;
const BLOCK: usize = SDIO_BLOCK_SZ as usize;

/// Largest part of `len` bytes that the controller transfers at once, together with `extra` bytes.
fn part_len(len: usize, extra: usize) -> usize {
    const MAX: usize = 0x200;
    let total = (len + extra).min(MAX);
    (if total < BLOCK { total } else { total / BLOCK * BLOCK }) - extra
}

impl<S: System> Device<S> {
    /// Sends a command to the boot loader.
    #[doc(alias = "ar6kBmiBufferSend")]
    pub fn bmi_send(&self, command: &[u8]) -> Result<(), Error> {
        while self.read::<u32>(regs::COUNT_DEC)? & 0xff == 0 {}
        self.send_blocks(command)
    }

    /// Reads the answer to a command.
    #[doc(alias = "ar6kBmiBufferRecv")]
    pub fn bmi_receive(&self, answer: &mut [u8]) -> Result<(), Error> {
        self.receive_blocks(answer)
    }

    fn bmi_command(&self, id: Ar6kBmiCommand, args: &[u32]) -> Result<(), Error> {
        let mut command = [0; COMMAND_LEN];
        let words = command.as_chunks_mut().0;
        for (out, word) in words.iter_mut().zip([id as u32].iter().chain(args)) {
            *out = word.to_le_bytes();
        }
        self.bmi_send(&command[..4 + 4 * args.len()])
    }

    fn bmi_receive_value<T: Wire>(&self) -> Result<T, Error> {
        let mut buffer = [0; 8];
        let bytes = &mut buffer[..T::SIZE];
        self.bmi_receive(bytes)?;
        Ok(T::decode(bytes))
    }

    /// Leaves the boot loader and starts the firmware.
    #[doc(alias = "ar6kBmiDone")]
    pub fn bmi_done(&self) -> Result<(), Error> {
        self.bmi_command(Ar6kBmiCommand::Done, &[])
    }

    #[doc(alias = "ar6kBmiReadMemory")]
    pub fn bmi_read_memory(&self, mut addr: u32, mut out: &mut [u8]) -> Result<(), Error> {
        while !out.is_empty() {
            let (part, rest) = out.split_at_mut(part_len(out.len(), 0));
            self.bmi_command(Ar6kBmiCommand::ReadMemory, &[addr, part.len() as u32])?;
            self.bmi_receive(part)?;
            addr += part.len() as u32;
            out = rest;
        }
        Ok(())
    }

    #[doc(alias = "ar6kBmiWriteMemory")]
    pub fn bmi_write_memory(&self, mut addr: u32, mut data: &[u8]) -> Result<(), Error> {
        let mut command = [0; 0x200];
        while !data.is_empty() {
            let (part, rest) = data.split_at(part_len(data.len(), COMMAND_LEN));
            (Ar6kBmiCommand::WriteMemory as u32).encode(&mut command);
            addr.encode(&mut command[4..]);
            (part.len() as u32).encode(&mut command[8..]);
            let total = COMMAND_LEN + part.len();
            command[COMMAND_LEN..total].copy_from_slice(part);
            self.bmi_send(&command[..total])?;
            addr += part.len() as u32;
            data = rest;
        }
        Ok(())
    }

    #[doc(alias = "ar6kBmiWriteMemoryWord")]
    pub fn bmi_write_memory_word(&self, addr: u32, value: u32) -> Result<(), Error> {
        self.bmi_write_memory(addr, &value.to_le_bytes())
    }

    #[doc(alias = "ar6kBmiReadSocReg")]
    pub fn bmi_read_soc_reg(&self, addr: u32) -> Result<u32, Error> {
        self.bmi_command(Ar6kBmiCommand::ReadSocRegister, &[addr])?;
        self.bmi_receive_value()
    }

    #[doc(alias = "ar6kBmiWriteSocReg")]
    pub fn bmi_write_soc_reg(&self, addr: u32, value: u32) -> Result<(), Error> {
        self.bmi_command(Ar6kBmiCommand::WriteSocRegister, &[addr, value])
    }

    #[doc(alias = "ar6kBmiGetTargetInfo")]
    pub fn bmi_get_target_info(&self) -> Result<Ar6kBmiTargetInfo, Error> {
        /// Newer boot loaders send this and a size before the information.
        const SENTINEL: u32 = u32::MAX;
        const TYPE_AR6001: u32 = 1;

        self.bmi_command(Ar6kBmiCommand::GetTargetInfo, &[])?;
        let target_ver = self.bmi_receive_value()?;
        if target_ver != SENTINEL {
            return Ok(Ar6kBmiTargetInfo { target_ver, target_type: TYPE_AR6001 });
        }
        let size: u32 = self.bmi_receive_value()?;
        if size as usize != 4 + Ar6kBmiTargetInfo::SIZE {
            return Err(Error::Protocol);
        }
        self.bmi_receive_value()
    }
}
