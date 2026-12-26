// Built for each chip with: avr-gcc -mmcu=<chip> -DF_CPU=16000000UL -Os
// The same output was checked in the simavr simulator.
// Timers, interrupts, UART, EEPROM test for older ATmega chips.
#include <avr/io.h>
#include <avr/interrupt.h>
#include <avr/eeprom.h>
#include <stdio.h>
#include <util/delay.h>

#if defined(__AVR_ATmega128__)
#define UDRx UDR0
#define UCSRAx UCSR0A
#define UCSRBx UCSR0B
#define UBRRLx UBRR0L
#define UDREx UDRE0
#define TXENx TXEN0
#define RXENx RXEN0
#define RXCx RXC0
#else
#define UDRx UDR
#define UCSRAx UCSRA
#define UCSRBx UCSRB
#define UBRRLx UBRRL
#define UDREx UDRE
#define TXENx TXEN
#define RXENx RXEN
#define RXCx RXC
#endif

static int uput(char c, FILE *f) {
    if (c == '\n') uput('\r', f);
    while (!(UCSRAx & (1 << UDREx)));
    UDRx = c;
    return 0;
}
static FILE out = FDEV_SETUP_STREAM(uput, NULL, _FDEV_SETUP_WRITE);

volatile uint16_t t0ovf, t1cmp, t2cmp, ext0;

ISR(TIMER0_OVF_vect) { t0ovf++; }
#if defined(TIMER1_COMPA_vect)
ISR(TIMER1_COMPA_vect) { t1cmp++; }
#endif
#if defined(TIMER2_COMP_vect)
ISR(TIMER2_COMP_vect) { t2cmp++; }
#endif
ISR(INT0_vect) { ext0++; }

int main(void) {
    UBRRLx = 103; // 9600 at 16 MHz
#if !defined(__AVR_ATmega128__)
    UBRRH = 0;
#endif
    UCSRBx = (1 << TXENx) | (1 << RXENx);
    stdout = &out;
    printf("start %s\n", "ok");
    // Timer 0: overflow interrupt, clk/64
#if defined(__AVR_ATmega8__)
    TCCR0 = 3;
#elif defined(__AVR_ATmega128__)
    TCCR0 = 4; // clk/64 on the m128's timer 0
#else
    TCCR0 = 3;
#endif
    TIMSK |= (1 << TOIE0);
    // Timer 1: CTC, 1 kHz (clk/64, OCR1A=249)
    TCCR1A = 0;
    TCCR1B = (1 << WGM12) | 3;
    OCR1A = 249;
    TIMSK |= (1 << OCIE1A);
    // Timer 2: CTC compare, clk/64
#if defined(__AVR_ATmega128__)
    TCCR2 = (1 << WGM21) | 3;
#else
    TCCR2 = (1 << WGM21) | 4;
#endif
    OCR2 = 124;
    TIMSK |= (1 << OCIE2);
    sei();
    eeprom_write_byte((uint8_t *)10, 0x5A);
    uint8_t e = eeprom_read_byte((uint8_t *)10);
    _delay_ms(100);
    cli();
    uint16_t a = t0ovf, b = t1cmp, c = t2cmp;
    sei();
    printf("t0=%u t1=%u t2=%u ee=%02X\n", a, b, c, e);
    // Software pin toggling on port B
    DDRB = 0xFF;
    PORTB = 0xA5;
    printf("pinb=%02X\n", PINB);
    volatile uint32_t x = 123456789UL;
    x = x / 1234 + x % 97;
    printf("math=%lu\n", (unsigned long)x);
    printf("done\n");
    for (;;) {
        if (UCSRAx & (1 << RXCx)) {
            char ch = UDRx;
            printf("got %c\n", ch);
        }
    }
}
