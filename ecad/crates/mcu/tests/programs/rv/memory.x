SECTIONS {
  .text 0x80000000 : { KEEP(*(.first)) *(.text*) *(.rodata* .srodata*) }
  /DISCARD/ : { *(.eh_frame*) *(.data* .sdata*) *(.bss* .sbss*) }
}
