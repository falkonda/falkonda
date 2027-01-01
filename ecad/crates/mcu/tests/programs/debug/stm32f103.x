ENTRY(begin)
SECTIONS {
  .text 0x08000000 : { LONG(0x20005000) KEEP(*(.vectors)) *(.text*) *(.rodata*) }
  .bss 0x20000000 (NOLOAD) : { *(.bss*) *(.data*) }
  /DISCARD/ : { *(.ARM.*) }
}
