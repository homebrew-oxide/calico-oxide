/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Memory layout of ARM9 programs for DS and DSi. */

ENTRY(__ds9_bootstub)

MEMORY {
	/* Where the loader puts the binaries */
	lma9    : ORIGIN = 0x2004000, LENGTH = 0x27c000
	lma9i   : ORIGIN = 0x2400000, LENGTH = 0x280000

	/* Where the startup code moves them */
	vectors : ORIGIN = 0x0000000, LENGTH = 0x20
	itcm    : ORIGIN = 0x1ff8020, LENGTH = 0x7fe0
	main    : ORIGIN = 0x2001000, LENGTH = 0xf7f000
	dtcm    : ORIGIN = 0x2ff0000, LENGTH = 0x3b80   /* The rest holds stacks and BIOS variables */
	dldi    : ORIGIN = 0x380b000, LENGTH = 0x4000   /* Copied by the ARM7 */
	stub    : ORIGIN = 0xe000000, LENGTH = 0x4000   /* Placeholder, runs from its load address */
}

PHDRS {
	stub    PT_LOAD FLAGS(7);
	crt0    PT_LOAD FLAGS(7);
	dldi    PT_LOAD FLAGS(7);
	vectors PT_LOAD FLAGS(7);
	itcm    PT_LOAD FLAGS(7);
	dtcm    PT_LOAD FLAGS(7);
	main    PT_LOAD FLAGS(7);
	ldlist  PT_LOAD FLAGS(7);
	bss     PT_LOAD FLAGS(7);
	tls     PT_TLS;

	/* The extra flag marks segments of the DSi binary */
	twl     PT_LOAD FLAGS(0x100007);
	twlld   PT_LOAD FLAGS(0x100007);
}

PROVIDE_HIDDEN( __sp_usr     = ORIGIN(dtcm) + LENGTH(dtcm) );
PROVIDE_HIDDEN( __sp_irq     = __sp_usr + 0x400            );
PROVIDE_HIDDEN( __sp_svc     = __sp_irq + 0x40             );
PROVIDE_HIDDEN( __irq_flags  = __sp_svc + 0x38             );
PROVIDE_HIDDEN( __irq_vector = __sp_svc + 0x3c             );

/* Stack size of the main thread, unless the program has a definition of its own */
PROVIDE( __stacksize__ = __default_stacksize );

/* The code in .twl is not there in DS mode, so only .dsi_gate may refer to it */
NOCROSSREFS_TO( .twl .crt0 .itcm .dtcm .main .tdata )

SECTIONS {
	/* The loader may encrypt the first 2K */
	.secure : {
		. += 2K - 4;
		LONG(0)
	} >stub AT>lma9 :stub = 0

	.bootstub : {
		KEEP( *(.bootstub .bootstub.*) )
		. = ALIGN(32);
	} >stub AT>lma9 :stub = 0

	.crt0 : ALIGN(32) {
		KEEP( *(.crt0 .crt0.*) )
		. = ALIGN(32);
	} >main AT>lma9 :crt0 = 0xff

	__crt0_lma   = LOADADDR(.crt0);
	__crt0_start = ADDR(.crt0);
	__crt0_end   = ADDR(.crt0) + SIZEOF(.crt0);

	ASSERT( __crt0_end <= LOADADDR(.bootstub) || __crt0_start >= LOADADDR(.bootstub) + SIZEOF(.bootstub),
		"crt0 overlaps the bootstub" )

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

	.main : ALIGN(32) {
		*(.text.hot .text.hot.*)
		*(.text .text.*)
		*(.rodata .rodata.*)
		. = ALIGN(4);
		__default_stacksize = .;
		LONG(0)
		__init_array_start = .;
		KEEP( *(SORT_BY_INIT_PRIORITY(.init_array.*)) )
		KEEP( *(.init_array) )
		__init_array_end = .;
		*(.data .data.*)
		. = ALIGN(32);
	} >main AT>lma9 :main = 0xff

	/* Functions that check for DSi mode before they call something in .twl */
	.dsi_gate : ALIGN(4) {
		*(.dsi_gate .dsi_gate.*)
	} >main AT>lma9 :main = 0xff

	__main_start = ADDR(.main);
	ASSERT( LOADADDR(.dtcm) + SIZEOF(.dtcm) == LOADADDR(.main), "gap before main" )

	/* Initial contents of thread-local storage. Every thread gets a copy. */
	.tdata : ALIGN(8) {
		*(.tdata .tdata.*)
		. = ALIGN(8);
	} >main AT>lma9 :main :tls = 0xff

	.tbss (NOLOAD) : {
		*(.tbss .tbss.*)
		. = ALIGN(8);
	} >main :main :tls

	__tls_image    = ADDR(.tdata);
	__tls_image_sz = SIZEOF(.tdata);
	__tls_sz       = SIZEOF(.tdata) + SIZEOF(.tbss);
	__main_end     = ADDR(.tdata) + SIZEOF(.tdata);
	ASSERT( ALIGNOF(.tdata) <= 8 && ALIGNOF(.tbss) <= 8, "thread-local data is overaligned" )

	/* Segments that are only described here do not take part in the copy loop */
	.loadlist : {
		LONG(__itcm_start)
		LONG(__itcm_end)
		LONG(__itcm_end)

		LONG(__dtcm_start)
		LONG(__dtcm_end)
		LONG(__dtcm_bss_end)

		LONG(__main_start)
		LONG(__main_end)
		LONG(__main_bss_end)
	} >stub AT>lma9 :ldlist = 0xff

	__loadlist_lma   = __itcm_lma;
	__loadlist_start = LOADADDR(.loadlist);
	__loadlist_end   = LOADADDR(.loadlist) + SIZEOF(.loadlist);

	.main.bss ALIGN(__main_end, 32) (NOLOAD) : {
		__tls_main = .;
		. += __tls_sz;
		*(.bss .bss.*)
		*(COMMON)
		. = ALIGN(4);
	} >main :bss

	__main_bss_end   = ADDR(.main.bss) + SIZEOF(.main.bss);
	__heap_start_ntr = __main_bss_end;
	ASSERT( __main_bss_end <= 0x2380000, "the DS sections do not fit into 3.5 MB" )

	/* Code and data that only exist on DSi */
	.twl : ALIGN(32) {
		*(.twl .twl.*)
		. = ALIGN(32);
	} >main AT>lma9i :twl = 0xff

	__twl_lma   = LOADADDR(.twl);
	__twl_start = ADDR(.twl);
	__twl_end   = ADDR(.twl) + SIZEOF(.twl);

	.twl.bss (NOLOAD) : {
		*(.bss_twl .bss_twl.*)
		. = ALIGN(4);
	} >main :twl

	__twl_bss_end    = ADDR(.twl.bss) + SIZEOF(.twl.bss);
	__heap_start_twl = __twl_bss_end;

	.twl.loadlist : {
		LONG(__twl_start)
		LONG(__twl_end)
		LONG(__twl_bss_end)
	} >stub AT>lma9i :twlld = 0xff

	__twl_loadlist_lma   = __twl_lma;
	__twl_loadlist_start = LOADADDR(.twl.loadlist);
	__twl_loadlist_end   = LOADADDR(.twl.loadlist) + SIZEOF(.twl.loadlist);

	/DISCARD/ : {
		*(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*)
		*(.eh_frame .eh_frame.* .eh_frame_hdr)
		*(.note.GNU-stack)
	}
}
