/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Memory layout of GBA programs on a cartridge. */

ENTRY(__gba_rom_header)

MEMORY {
	rom   : ORIGIN = 0x8000000, LENGTH = 0x2000000
	ewram : ORIGIN = 0x2000000, LENGTH = 0x40000
	iwram : ORIGIN = 0x3000000, LENGTH = 0x7c00   /* The rest holds stacks and BIOS variables */
}

REGION_ALIAS("image", rom)

SECTIONS {
	.start : {
		KEEP( *(.romhdr.cart) )
		KEEP( *(.crt0.cart) )
	} >image = 0xff
}

INCLUDE gba-common.ld
