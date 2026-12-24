/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Memory layout of ARM9 programs for DS only, which start at the beginning of main RAM.
   Pack them with `ndstool -h 0x200`. With the default header size, the loader overwrites the first
   instructions, because it takes them for the secure area of a game card. */

ENTRY(__ds9_bootstub)

MEMORY {
	/* The loader puts most of the program where it stays */
	lma9    : ORIGIN = 0x2000000, LENGTH = 0x380000

	vectors : ORIGIN = 0x0000000, LENGTH = 0x20
	itcm    : ORIGIN = 0x1ff8020, LENGTH = 0x7fe0
	dtcm    : ORIGIN = 0x2ff0000, LENGTH = 0x3b80   /* The rest holds stacks and BIOS variables */
	dldi    : ORIGIN = 0x380b000, LENGTH = 0x4000   /* Copied by the ARM7 */
}

PHDRS {
	main    PT_LOAD FLAGS(7);
	dldi    PT_LOAD FLAGS(7);
	vectors PT_LOAD FLAGS(7);
	itcm    PT_LOAD FLAGS(7);
	dtcm    PT_LOAD FLAGS(7);
	bss     PT_LOAD FLAGS(7);
	tls     PT_TLS;
}

PROVIDE_HIDDEN( __sp_usr     = ORIGIN(dtcm) + LENGTH(dtcm) );
PROVIDE_HIDDEN( __sp_irq     = __sp_usr + 0x400            );
PROVIDE_HIDDEN( __sp_svc     = __sp_irq + 0x40             );
PROVIDE_HIDDEN( __irq_flags  = __sp_svc + 0x38             );
PROVIDE_HIDDEN( __irq_vector = __sp_svc + 0x3c             );

/* Stack size of the main thread, unless the program has a definition of its own */
PROVIDE( __stacksize__ = __default_stacksize );

/* The startup code runs in place, so its copy loop only touches unused memory */
__crt0_lma   = ORIGIN(dtcm);
__crt0_start = ORIGIN(dtcm);
__crt0_end   = ORIGIN(dtcm) + 32;

/* No code or data for DSi */
__twl_loadlist_lma   = 0;
__twl_loadlist_start = 0;
__twl_loadlist_end   = 0;

SECTIONS {
	.crt0 : {
		KEEP( *(.bootstub .bootstub.*) )
		KEEP( *(.crt0 .crt0.*) )
		. = ALIGN(4);
	} >lma9 :main = 0xff

	.loadlist : {
		LONG(__itcm_start)
		LONG(__itcm_end)
		LONG(__itcm_end)

		LONG(__dtcm_start)
		LONG(__dtcm_end)
		LONG(__dtcm_bss_end)

		LONG(__main_bss_start)
		LONG(__main_bss_start)
		LONG(__main_bss_end)
	} >lma9 :main = 0xff

	.main : ALIGN(32) {
		*(.text.hot .text.hot.*)
		*(.text .text.*)
		*(.rodata .rodata.*)
		*(.twl .twl.* .dsi_gate .dsi_gate.*)
		. = ALIGN(4);
		__default_stacksize = .;
		LONG(0)
		__init_array_start = .;
		KEEP( *(SORT_BY_INIT_PRIORITY(.init_array.*)) )
		KEEP( *(.init_array) )
		__init_array_end = .;
		*(.data .data.*)
		. = ALIGN(32);
	} >lma9 :main = 0xff

	/* Initial contents of thread-local storage. Every thread gets a copy. */
	.tdata : ALIGN(8) {
		*(.tdata .tdata.*)
		. = ALIGN(8);
	} >lma9 :main :tls = 0xff

	.tbss (NOLOAD) : {
		*(.tbss .tbss.*)
		. = ALIGN(8);
	} >lma9 :main :tls

	__tls_image    = ADDR(.tdata);
	__tls_image_sz = SIZEOF(.tdata);
	__tls_sz       = SIZEOF(.tdata) + SIZEOF(.tbss);
	ASSERT( ALIGNOF(.tdata) <= 8 && ALIGNOF(.tbss) <= 8, "thread-local data is overaligned" )

	.dldi : ALIGN(32) {
		*(.dldi)
		. = ALIGN(32);
	} >dldi AT>lma9 :dldi = 0x00

	__dldi_lma = SIZEOF(.dldi) ? LOADADDR(.dldi) : 0;

	.vectors : {
		KEEP( *(.vectors) )
	} >vectors AT>lma9 :vectors = 0xff

	.itcm : {
		*(.itcm .itcm.*)
		. = ALIGN(32);
	} >itcm AT>lma9 :itcm = 0xff

	/* The vectors are copied together with the rest of ITCM, which is mirrored at 0 */
	__itcm_lma   = LOADADDR(.vectors);
	__itcm_start = ADDR(.itcm) - SIZEOF(.vectors);
	__itcm_end   = ADDR(.itcm) + SIZEOF(.itcm);
	ASSERT( __itcm_lma + SIZEOF(.vectors) == LOADADDR(.itcm), "gap between the vectors and ITCM" )

	.dtcm : ALIGN(32) {
		*(.dtcm .dtcm.*)
		. = ALIGN(32);
	} >dtcm AT>lma9 :dtcm = 0xff

	__dtcm_start = ADDR(.dtcm);
	__dtcm_end   = ADDR(.dtcm) + SIZEOF(.dtcm);
	ASSERT( __itcm_lma + __itcm_end - __itcm_start == LOADADDR(.dtcm), "gap before DTCM" )

	.dtcm.bss (NOLOAD) : {
		*(.sbss .sbss.*)
		. = ALIGN(4);
	} >dtcm :dtcm

	__dtcm_bss_end = ADDR(.dtcm.bss) + SIZEOF(.dtcm.bss);

	__loadlist_lma   = __itcm_lma;
	__loadlist_start = LOADADDR(.loadlist);
	__loadlist_end   = LOADADDR(.loadlist) + SIZEOF(.loadlist);

	/* Takes the place of the sections above, once they were copied */
	.main.bss ALIGN(LOADADDR(.dldi), 32) (NOLOAD) : AT(ALIGN(LOADADDR(.dtcm) + SIZEOF(.dtcm), 32)) {
		__tls_main = .;
		. += __tls_sz;
		*(.bss .bss.*)
		*(.bss_twl .bss_twl.*)
		*(COMMON)
		. = ALIGN(4);
	} >lma9 :bss

	__main_bss_start = ADDR(.main.bss);
	__main_bss_end   = ADDR(.main.bss) + SIZEOF(.main.bss);
	__heap_start_ntr = __main_bss_end;
	__heap_start_twl = __main_bss_end;
	ASSERT( __main_bss_end <= 0x2380000, "the program does not fit into 3.5 MB" )

	/DISCARD/ : {
		*(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*)
		*(.eh_frame .eh_frame.* .eh_frame_hdr)
		*(.note.GNU-stack)
	}
}
