#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#ifdef __SDCC
#include <8052.h>
int putchar(int c){ while(!TI); TI=0; SBUF=c; return c; }
static void uart_init(void){ SCON=0x50; TMOD=0x20; TH1=0xFD; TL1=0xFD; TR1=1; TI=1; }
#else
static void uart_init(void){}
#endif
long fib(int n) __reentrant { return n<2?n:fib(n-1)+fib(n-2); }
int cmp(const void*a,const void*b) __reentrant { return *(int*)a-*(int*)b; }
void test(void){
  unsigned long x=123456789UL; long y=-98765; float f=3.14159f; int arr[10]={9,3,-7,100,0,42,-1000,5,5,1};
  unsigned char i; unsigned long h=5381; char buf[40];
  uart_init();
  printf("A %lu %ld\n", x*7UL/13UL, y*31L/7L);
  printf("B %ld %lu\n", fib(15), x%1000UL);
  printf("C %d %d\n", (int)(f*1000.0f), (int)(f/7.0f*100000.0f));
}
void test2(void){ int arr[10]={9,3,-7,100,0,42,-1000,5,5,1}; unsigned char i;
  qsort(arr,10,sizeof(int),cmp);
  for(i=0;i<10;i++) printf("%d,",arr[i]);
  printf("\n");
}
void test3(void){ unsigned char i; unsigned long h=5381; char buf[40];
  for(i=0;i<200;i++){ h=((h<<5)+h)^(i*37u); }
  printf("D %lu\n", h);
  sprintf(buf,"%04x-%u-%c",0xBEEF,(unsigned)65000,'z');
  printf("E %s %d\n", buf, (int)strlen(buf));
}
void test4(void){ volatile unsigned char a=0x99,b=0x01; unsigned int s; signed char sc; int t; s=a+b; sc=(signed char)a; t=sc>>2; printf("F %u %d %u\n", s, t, (unsigned)(a*b*3u));
  printf("END\n");
}
void main(void){ test(); test2(); test3(); test4(); while(1); }
