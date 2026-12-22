#include <8052.h>
/* Serial echo at 9600 baud using Timer 2 as the baud-rate generator (11.0592 MHz). Sends "HI" first, then upper-cases what it receives. */
void tx(char c){ SBUF=c; while(!TI); TI=0; }
void main(void){ SCON=0x50; RCAP2H=0xFF; RCAP2L=0xDC; TH2=0xFF; TL2=0xDC; T2CON=0x34; tx('H'); tx('I');
  while(1){ if(RI){ char c=SBUF; RI=0; if(c>='a'&&c<='z') c-=32; tx(c);} } }
