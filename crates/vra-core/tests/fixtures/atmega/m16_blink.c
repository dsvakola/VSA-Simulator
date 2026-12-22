// ATmega16 test: blinks PB0 every 100 ms and prints a count on the serial port.
// Built with: avr-gcc -mmcu=atmega16 -DF_CPU=16000000UL -Os
#include <avr/io.h>
#include <util/delay.h>

static void put(char c) {
    while (!(UCSRA & (1 << UDRE)));
    UDR = c;
}

int main(void) {
    UBRRH = 0;
    UBRRL = 103;
    UCSRB = (1 << TXEN);
    DDRB = 1;
    for (uint8_t n = 0;; n++) {
        PORTB ^= 1;
        put('0' + n % 10);
        _delay_ms(100);
    }
}
