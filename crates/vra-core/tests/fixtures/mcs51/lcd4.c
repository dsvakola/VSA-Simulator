/* 16x2 LCD in 4-bit mode on port 2: RS = P2.0, E = P2.1, D4..D7 = P2.4..P2.7 (RW to ground). */
#include <8052.h>
#define RS P2_0
#define EN P2_1
void delay_ms(unsigned int ms){ unsigned int i; unsigned char j; for(i=0;i<ms;i++) for(j=0;j<120;j++); }
void pulse(void){ EN=1; EN=0; }
void nibble(unsigned char n){ P2 = (P2 & 0x0F) | (n & 0xF0); pulse(); }
void cmd(unsigned char c){ RS=0; nibble(c); nibble(c<<4); delay_ms(2); }
void dat(unsigned char c){ RS=1; nibble(c); nibble(c<<4); delay_ms(1); }
void puts_lcd(const char *s){ while(*s) dat(*s++); }
void main(void){
  delay_ms(20); RS=0; nibble(0x30); delay_ms(5); nibble(0x30); delay_ms(1); nibble(0x30); nibble(0x20);
  cmd(0x28); cmd(0x0C); cmd(0x06); cmd(0x01);
  puts_lcd("HELLO 8051"); cmd(0xC0); puts_lcd("VSA Simulator");
  while(1);
}
