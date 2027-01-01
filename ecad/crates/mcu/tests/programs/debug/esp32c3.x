ENTRY(begin)
SECTIONS {
  .told 0x3C000020 : { LONG(0xABCD5432) . += 252; }
  .text 0x40380000 : { KEEP(*(.first)) *(.text*) }
  .rodata 0x3FC90000 : { *(.rodata* .srodata*) }
  .bss 0x3FC91000 (NOLOAD) : { *(.bss* .sbss*) *(.data* .sdata*) }
  /DISCARD/ : { *(.eh_frame*) }
}
