// ATmega16 test: prints the ADC0 (PA0) reading every 50 ms.
// Built with: avr-gcc -mmcu=atmega16 -DF_CPU=16000000UL -Os
#include <avr/io.h>
#include <stdio.h>
#include <util/delay.h>

static int put(char c, FILE *f) {
    (void)f;
    while (!(UCSRA & (1 << UDRE)));
    UDR = c;
    return 0;
}
static FILE out = FDEV_SETUP_STREAM(put, NULL, _FDEV_SETUP_WRITE);

int main(void) {
    UBRRH = 0;
    UBRRL = 103;
    UCSRB = (1 << TXEN);
    stdout = &out;
    ADMUX = (1 << REFS0);
    ADCSRA = (1 << ADEN) | 7;
    for (;;) {
        ADCSRA |= (1 << ADSC);
        while (ADCSRA & (1 << ADSC));
        printf("%u\n", ADC);
        _delay_ms(50);
    }
}
