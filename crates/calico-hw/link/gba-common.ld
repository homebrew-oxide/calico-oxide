/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Common part of gba-cart.ld and gba-mb.ld. */

PROVIDE_HIDDEN( __sp_usr     = ORIGIN(iwram) + LENGTH(iwram) );
PROVIDE_HIDDEN( __sp_irq     = __sp_usr + 0x3a0              );
PROVIDE_HIDDEN( __sp_svc     = __sp_irq + 0x40               );
PROVIDE_HIDDEN( __irq_flags  = __sp_svc + 0x18               );
PROVIDE_HIDDEN( __boot_flag  = __sp_svc + 0x1a               );
PROVIDE_HIDDEN( __irq_vector = __sp_svc + 0x1c               );

SECTIONS {
	__gba_boot_mode   = ADDR(.start) + 0xc4;
	__gba_mb_slave_id = ADDR(.start) + 0xc5;

	.text : {
		*(.text.hot .text.hot.*)
		*(.text .text.*)
		. = ALIGN(4);
	} >image = 0xff

	.rodata : {
		*(.rodata .rodata.*)
		. = ALIGN(4);
		__init_array_start = .;
		KEEP( *(SORT_BY_INIT_PRIORITY(.init_array.*)) )
		KEEP( *(.init_array) )
		__init_array_end = .;
	} >image = 0xff

	/* Slow, but large */
	.ewram : ALIGN(8) {
		*(.ewram .ewram.*)
		. = ALIGN(4);
	} >ewram AT>image = 0xff

	__ewram_lma   = LOADADDR(.ewram);
	__ewram_start = ADDR(.ewram);
	__ewram_end   = ADDR(.ewram) + SIZEOF(.ewram);

	/* Fast */
	.iwram : ALIGN(8) {
		*(.itcm .itcm.*)
		*(.iwram .iwram.*)
		*(.dtcm .dtcm.*)
		*(.data .data.*)
		. = ALIGN(8);
	} >iwram AT>image = 0xff

	/* Initial contents of thread-local storage. Every thread gets a copy. */
	.tdata : ALIGN(8) {
		*(.tdata .tdata.*)
		. = ALIGN(8);
	} >iwram AT>image = 0xff

	.tbss (NOLOAD) : {
		*(.tbss .tbss.*)
		. = ALIGN(8);
	} >iwram

	__tls_image    = ADDR(.tdata);
	__tls_image_sz = SIZEOF(.tdata);
	__tls_sz       = SIZEOF(.tdata) + SIZEOF(.tbss);
	ASSERT( ALIGNOF(.tdata) <= 8 && ALIGNOF(.tbss) <= 8, "thread-local data is overaligned" )

	__iwram_lma   = LOADADDR(.iwram);
	__iwram_start = ADDR(.iwram);
	__iwram_end   = ADDR(.tdata) + SIZEOF(.tdata);
	ASSERT( LOADADDR(.tdata) - __iwram_lma == ADDR(.tdata) - __iwram_start, "gap in IWRAM" )

	.iwram.bss __iwram_end (NOLOAD) : ALIGN(8) {
		__tls_main = .;
		. += __tls_sz;
		__dma_fill = .;
		. += 16;
		*(.bss .bss.*)
		*(COMMON)
		. = ALIGN(4);
	} >iwram

	.ewram.bss (NOLOAD) : ALIGN(8) {
		*(.sbss .sbss.*)
		. = ALIGN(4);
	} >ewram

	__ewram_bss_start = ADDR(.ewram.bss);
	__ewram_bss_end   = ADDR(.ewram.bss) + SIZEOF(.ewram.bss);
	__heap_start      = __ewram_bss_end;
	__heap_end        = ORIGIN(ewram) + LENGTH(ewram);

	/DISCARD/ : {
		*(.romhdr.*)
		*(.crt0.*)
		*(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*)
		*(.eh_frame .eh_frame.* .eh_frame_hdr)
		*(.note.GNU-stack)
	}
}
