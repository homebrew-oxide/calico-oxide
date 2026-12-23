// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

#[doc(alias = "SVC_SET_SIZE_16")]
pub const fn svc_set_size_16(sz: u32) -> u32 {
    (sz / 2) & 0x1fffff
}

#[doc(alias = "SVC_SET_SIZE_32")]
pub const fn svc_set_size_32(sz: u32) -> u32 {
    (sz / 4) & 0x1fffff
}

pub const SVC_SET_FIXED: u32 = 1 << 24;

pub const SVC_SET_UNIT_16: u32 = 0 << 26;

pub const SVC_SET_UNIT_32: u32 = 1 << 26;

pub const SVC_RSA_HEAP_SZ: u32 = 0x1000;

pub const SVC_RSA_BUFFER_SZ: u32 = 0x80;

pub const SVC_SHA1_DIGEST_SZ: u32 = 0x14;
