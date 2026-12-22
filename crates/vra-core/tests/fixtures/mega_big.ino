// A program over 64 KB: a big table in flash, read with far pointers,
// and code placed above 64 KB called through function pointers.
#include <avr/pgmspace.h>
#define N 30000
#define T(i) ((uint8_t)(((i) % 256) * 7 + 3))
#define R10(i) T(i), T(i+1), T(i+2), T(i+3), T(i+4), T(i+5), T(i+6), T(i+7), T(i+8), T(i+9)
#define R100(i) R10(i), R10(i+10), R10(i+20), R10(i+30), R10(i+40), R10(i+50), R10(i+60), R10(i+70), R10(i+80), R10(i+90)
#define R1000(i) R100(i), R100(i+100), R100(i+200), R100(i+300), R100(i+400), R100(i+500), R100(i+600), R100(i+700), R100(i+800), R100(i+900)
#define R10000(i) R1000(i), R1000(i+1000), R1000(i+2000), R1000(i+3000), R1000(i+4000), R1000(i+5000), R1000(i+6000), R1000(i+7000), R1000(i+8000), R1000(i+9000)
const uint8_t tableA[N] PROGMEM = { R10000(0), R10000(10000), R10000(20000) };
const uint8_t tableB[N] PROGMEM = { R10000(0), R10000(10000), R10000(20000) };
const uint8_t tableC[N] PROGMEM = { R10000(0), R10000(10000), R10000(20000) };

typedef long (*Fn)(long);
long twice(long x) { return 2 * x; }
long plus5(long x) { return x + 5; }
volatile Fn fns[2] = { twice, plus5 };

long sumFar(uint_farptr_t base, long n) {
  long s = 0;
  for (long i = 0; i < n; i++) s += pgm_read_byte_far(base + i);
  return s;
}

void setup() {
  Serial.begin(9600);
  long expect = 0;
  for (long i = 0; i < N; i++) expect += (uint8_t)(i * 7 + 3);
  long a = sumFar(pgm_get_far_address(tableA), N);
  long b = sumFar(pgm_get_far_address(tableB), N);
  long c = sumFar(pgm_get_far_address(tableC), N);
  Serial.print("expect=");
  Serial.println(expect);
  Serial.print("A=");
  Serial.println(a);
  Serial.print("B=");
  Serial.println(b);
  Serial.print("C=");
  Serial.println(c);
  Serial.print("fn=");
  Serial.println(fns[0](21) + fns[1](0));
  Serial.print("addrC=0x");
  Serial.println((unsigned long)pgm_get_far_address(tableC), HEX);
}

void loop() {}
