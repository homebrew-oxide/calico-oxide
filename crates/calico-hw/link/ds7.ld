/* SPDX-License-Identifier: ZPL-2.1 */
/* SPDX-FileCopyrightText: Copyright fincs, devkitPro */
/* Memory layout of ARM7 programs for DS and DSi. */

ENTRY(__ds7_bootstub)

MEMORY {
	/* Where the loader puts the binaries */
	lma7    : ORIGIN = 0x2380000, LENGTH = 0x40000
	lma7i   : ORIGIN = 0x2e80000, LENGTH = 0x108000

	/* Where the startup code moves them */
	main    : ORIGIN = 0x2fcc000, LENGTH = 0x28000
	twlwram : ORIGIN = 0x37c0000, LENGTH = 0x38000
	wram    : ORIGIN = 0x37f8000, LENGTH = 0x16c00   /* The rest holds stacks and BIOS variables */
}

PHDRS {
	crt0    PT_LOAD FLAGS(7);
	main    PT_LOAD FLAGS(7);
	wram    PT_LOAD FLAGS(7);
	ldlist  PT_LOAD FLAGS(7);
	bss     PT_LOAD FLAGS(7);
	tls     PT_TLS;

	/* The extra flag marks segments of the DSi binary */
	twlwram PT_LOAD FLAGS(0x100007);
	twlld   PT_LOAD FLAGS(0x100007);
}

PROVIDE_HIDDEN( __sys_start  = ORIGIN(wram) + LENGTH(wram) );
PROVIDE_HIDDEN( __sp_usr     = __sys_start + 0xf80         );
PROVIDE_HIDDEN( __sp_irq     = __sp_usr + 0x400            );
PROVIDE_HIDDEN( __sp_svc     = __sp_irq + 0x40             );
PROVIDE_HIDDEN( __irq_flags2 = __sp_svc + 0x00             );
PROVIDE_HIDDEN( __scfg_buf   = __sp_svc + 0x04             );
PROVIDE_HIDDEN( __dma_fill   = __sp_svc + 0x20             );
PROVIDE_HIDDEN( __irq_flags  = __sp_svc + 0x38             );
PROVIDE_HIDDEN( __irq_vector = __sp_svc + 0x3c             );

SECTIONS {
	/* Runs from its load address */
	.crt0 : {
		KEEP( *(.bootstub .bootstub.*) )
		KEEP( *(.crt0 .crt0.*) )
		. = ALIGN(32);
	} >lma7 :crt0 = 0xff

	/* Code and data that only exist on DSi */
	.twl : ALIGN(32) {
		*(.twl .twl.*)
		. = ALIGN(32);
	} >twlwram AT>lma7i :twlwram = 0xff

	__twl_lma   = LOADADDR(.twl);
	__twl_start = ADDR(.twl);
	__twl_end   = ADDR(.twl) + SIZEOF(.twl);

	.twl.bss (NOLOAD) : {
		*(.bss_twl .bss_twl.*)
		. = ALIGN(4);
	} >twlwram :twlwram

	__twl_bss_end = ADDR(.twl.bss) + SIZEOF(.twl.bss);

	/* Main RAM, for code that does not have to be fast */
	.main : ALIGN(32) {
		*(.main .main.*)
		. = ALIGN(32);
	} >main AT>lma7 :main = 0xff

	__main_lma   = LOADADDR(.main);
	__main_start = ADDR(.main);
	__main_end   = ADDR(.main) + SIZEOF(.main);

	.main.bss (NOLOAD) : {
		*(.sbss .sbss.*)
		. = ALIGN(4);
	} >main :main

	__main_bss_end = ADDR(.main.bss) + SIZEOF(.main.bss);
	__heap_start   = __main_bss_end;
	__heap_end     = ORIGIN(main) + LENGTH(main);

	.wram : ALIGN(32) {
		*(.itcm .itcm.*)
		*(.text.hot .text.hot.*)
		*(.text .text.*)
		*(.rodata .rodata.*)
		. = ALIGN(4);
		__init_array_start = .;
		KEEP( *(SORT_BY_INIT_PRIORITY(.init_array.*)) )
		KEEP( *(.init_array) )
		__init_array_end = .;
		*(.dtcm .dtcm.*)
		*(.data .data.*)
		. = ALIGN(32);
	} >wram AT>lma7 :wram = 0xff

	__wram_start = ADDR(.wram);
	ASSERT( __main_lma + SIZEOF(.main) == LOADADDR(.wram), "gap before WRAM" )

	/* Initial contents of thread-local storage. Every thread gets a copy. */
	.tdata : ALIGN(8) {
		*(.tdata .tdata.*)
		. = ALIGN(8);
	} >wram AT>lma7 :wram :tls = 0xff

	.tbss (NOLOAD) : {
		*(.tbss .tbss.*)
		. = ALIGN(8);
	} >wram :wram :tls

	__tls_image    = ADDR(.tdata);
	__tls_image_sz = SIZEOF(.tdata);
	__tls_sz       = SIZEOF(.tdata) + SIZEOF(.tbss);
	__wram_end     = ADDR(.tdata) + SIZEOF(.tdata);
	ASSERT( ALIGNOF(.tdata) <= 8 && ALIGNOF(.tbss) <= 8, "thread-local data is overaligned" )

	.wram.bss __wram_end (NOLOAD) : ALIGN(8) {
		__tls_main = .;
		. += __tls_sz;
		*(.bss .bss.*)
		*(COMMON)
		. = ALIGN(4);
	} >wram :bss

	__wram_bss_end = ADDR(.wram.bss) + SIZEOF(.wram.bss);

	.loadlist : {
		LONG(__main_start)
		LONG(__main_end)
		LONG(__main_bss_end)

		LONG(__wram_start)
		LONG(__wram_end)
		LONG(__wram_bss_end)
	} >lma7 :ldlist = 0xff

	__loadlist_lma   = __main_lma;
	__loadlist_start = LOADADDR(.loadlist);
	__loadlist_end   = LOADADDR(.loadlist) + SIZEOF(.loadlist);

	.twl.loadlist : {
		LONG(__twl_start)
		LONG(__twl_end)
		LONG(__twl_bss_end)
	} >lma7i :twlld = 0xff

	__twl_loadlist_lma   = __twl_lma;
	__twl_loadlist_start = LOADADDR(.twl.loadlist);
	__twl_loadlist_end   = LOADADDR(.twl.loadlist) + SIZEOF(.twl.loadlist);

	/DISCARD/ : {
		*(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*)
		*(.eh_frame .eh_frame.* .eh_frame_hdr)
		*(.note.GNU-stack)
	}
}
