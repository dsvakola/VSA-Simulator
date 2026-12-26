#include <8052.h>
/* Timer 0 interrupt every 50 ms at 12 MHz (50000 machine cycles): toggles P1.0. */
volatile unsigned char ticks;
void t0_isr(void) __interrupt(1) { TH0 = (65536-50000)>>8; TL0 = (65536-50000)&0xFF; P1_0 = !P1_0; ticks++; }
void main(void){ TMOD=0x01; TH0=(65536-50000)>>8; TL0=(65536-50000)&0xFF; ET0=1; EA=1; TR0=1; while(1){ P2 = ticks; } }
