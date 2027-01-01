MEMORY { FLASH : ORIGIN = 0x08000000, LENGTH = 64K  RAM : ORIGIN = 0x20000000, LENGTH = 20K }
ENTRY(start)
SECTIONS {
  .vectors ORIGIN(FLASH) : { LONG(ORIGIN(RAM) + LENGTH(RAM)); KEEP(*(.vectors)) } > FLASH
  .text : { *(.text .text.* .rodata .rodata.*) } > FLASH
  /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}
