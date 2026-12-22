#include <8052.h>
__sfr __at (0xA6) WDTRST;
/* Starts the watchdog and never feeds it: the chip resets every 16384 machine cycles. Counts resets in RAM 0x7F (kept over reset). */
__data __at (0x7F) unsigned char boots;
void main(void){ boots++; P1=boots; WDTRST=0x1E; WDTRST=0xE1; while(1); }
