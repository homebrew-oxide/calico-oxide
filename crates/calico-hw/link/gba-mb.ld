/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Memory layout of GBA programs that another console sends with the multiboot protocol. */

ENTRY(__gba_rom_header_mb)

MEMORY {
	ewram : ORIGIN = 0x2000000, LENGTH = 0x40000
	iwram : ORIGIN = 0x3000000, LENGTH = 0x7c00   /* The rest holds stacks and BIOS variables */
}

REGION_ALIAS("image", ewram)

SECTIONS {
	.start : {
		KEEP( *(.romhdr.mb) )
		KEEP( *(.crt0.mb) )
	} >image = 0xff
}

INCLUDE gba-common.ld
