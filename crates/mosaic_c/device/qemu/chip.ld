/* Flash and memory as large as the runner says, so that what doesn't fit fails here. */
MEMORY {
  FLASH (rx) : ORIGIN = 0x00000000, LENGTH = 512K
  RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 256K
}
ENTRY(start)
SECTIONS {
  .text : { KEEP(*(.vectors)) *(.text .text.*) *(.rodata .rodata.*) . = ALIGN(4); } > FLASH
  /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) } /* nothing unwinds here */
  _data_from = LOADADDR(.data);
  .data : { _data = .; *(.data .data.*) . = ALIGN(4); _data_end = .; } > RAM AT > FLASH
  .bss (NOLOAD) : { _bss = .; *(.bss .bss.* COMMON) . = ALIGN(4); _bss_end = .; } > RAM
  .stack (NOLOAD) : { . = ALIGN(8); _stack_end = .; . += 8K; _stack = .; } > RAM
}
