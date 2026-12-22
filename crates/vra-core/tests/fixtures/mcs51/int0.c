#include <8052.h>
/* Counts falling edges on INT0 (P3.2) into P2, and pulses on T1 (P3.5) into TL1 shown on P0. */
volatile unsigned char n;
void ex0_isr(void) __interrupt(0) { n++; }
void main(void){ IT0=1; EX0=1; EA=1; TMOD=0x50; TH1=0; TL1=0; TR1=1; while(1){ P2=n; P0=TL1; } }
